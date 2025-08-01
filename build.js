#!/usr/bin/env node

const fs = require('fs').promises;
const path = require('path');
const { Command } = require('commander');
const sharp = require('sharp');
const sqlite3 = require('sqlite3').verbose();
const { open } = require('sqlite');

class MBTilesWriter {
    constructor(filePath) {
        this.filePath = filePath;
        this.db = null;
    }

    async initialize() {
        // Remove existing file if it exists
        try {
            await fs.unlink(this.filePath);
        } catch (err) {
            // File doesn't exist, which is fine
        }

        // Open SQLite database
        this.db = await open({
            filename: this.filePath,
            driver: sqlite3.Database
        });

        // Create MBTiles schema
        await this.db.exec(`
            CREATE TABLE metadata (name text, value text);
            CREATE TABLE tiles (zoom_level integer, tile_column integer, tile_row integer, tile_data blob);
            CREATE UNIQUE INDEX tile_index on tiles (zoom_level, tile_column, tile_row);
        `);
    }

    async writeMetadata(metadata) {
        const stmt = await this.db.prepare('INSERT INTO metadata (name, value) VALUES (?, ?)');
        
        for (const [key, value] of Object.entries(metadata)) {
            await stmt.run(key, value);
        }
        
        await stmt.finalize();
    }

    async writeTile(coord, tileData) {
        // MBTiles uses TMS (Tile Map Service) coordinate system
        // Convert from XYZ to TMS (flip Y coordinate)
        const tmsY = (1 << coord.z) - 1 - coord.y;
        
        await this.db.run(
            'INSERT OR REPLACE INTO tiles (zoom_level, tile_column, tile_row, tile_data) VALUES (?, ?, ?, ?)',
            coord.z, coord.x, tmsY, tileData
        );
    }

    async close() {
        if (this.db) {
            await this.db.close();
        }
    }
}

class TiffToMBTilesConverter {
    constructor(options) {
        this.options = options;
        this.image = null;
        this.imageMetadata = null;
    }

    async loadImage() {
        console.log(`Loading TIFF image: ${this.options.input}`);
        
        this.image = sharp(this.options.input);
        this.imageMetadata = await this.image.metadata();
        
        console.log(`Image dimensions: ${this.imageMetadata.width}x${this.imageMetadata.height}`);
        
        if (!['tiff', 'tif'].includes(this.imageMetadata.format)) {
            throw new Error('Input file must be a TIFF or TIF file');
        }
    }

    calculateTileBounds(zoom) {
        const scale = 1 << zoom; // 2^zoom
        const tilesX = Math.ceil((this.imageMetadata.width / this.options.tileSize) * scale);
        const tilesY = Math.ceil((this.imageMetadata.height / this.options.tileSize) * scale);
        return { minX: 0, minY: 0, maxX: tilesX, maxY: tilesY };
    }

    async extractTile(tileX, tileY, zoom) {
        const scaleFactor = 1.0 / (1 << zoom);
        const scaledTileSize = Math.floor(this.options.tileSize * scaleFactor);
        
        // Calculate source coordinates in the original image
        const srcX = Math.floor(tileX * scaledTileSize);
        const srcY = Math.floor(tileY * scaledTileSize);
        
        // Ensure we don't go beyond image bounds
        const boundedSrcX = Math.min(srcX, this.imageMetadata.width - 1);
        const boundedSrcY = Math.min(srcY, this.imageMetadata.height - 1);
        const srcWidth = Math.min(scaledTileSize, this.imageMetadata.width - boundedSrcX);
        const srcHeight = Math.min(scaledTileSize, this.imageMetadata.height - boundedSrcY);
        
        try {
            // Extract and process the tile
            const tileBuffer = await this.image
                .clone()
                .extract({
                    left: boundedSrcX,
                    top: boundedSrcY,
                    width: srcWidth,
                    height: srcHeight
                })
                .resize(this.options.tileSize, this.options.tileSize, {
                    kernel: sharp.kernel.lanczos3,
                    fit: 'fill'
                })
                .png({
                    compressionLevel: 6,
                    adaptiveFiltering: true
                })
                .toBuffer();
                
            return tileBuffer;
        } catch (error) {
            console.error(`Error extracting tile ${tileX},${tileY} at zoom ${zoom}:`, error.message);
            // Return a transparent tile as fallback
            return await sharp({
                create: {
                    width: this.options.tileSize,
                    height: this.options.tileSize,
                    channels: 4,
                    background: { r: 0, g: 0, b: 0, alpha: 0 }
                }
            }).png().toBuffer();
        }
    }

    createMetadata() {
        return {
            name: this.options.name,
            description: this.options.description,
            version: '1.0',
            type: 'baselayer',
            format: 'png',
            minzoom: this.options.minZoom.toString(),
            maxzoom: this.options.maxZoom.toString(),
            // Calculate bounds (assuming the image covers the entire world for simplicity)
            // In a real implementation, you'd want to specify actual geographic bounds
            bounds: '-180,-85.051128779807,180,85.051128779807',
            center: '0,0,0',
            // Image metadata
            width: this.imageMetadata.width.toString(),
            height: this.imageMetadata.height.toString(),
            dpi: this.options.dpi.toString()
        };
    }

    async convert() {
        await this.loadImage();
        
        console.log(`Creating MBTiles file: ${this.options.output}`);
        const writer = new MBTilesWriter(this.options.output);
        await writer.initialize();
        
        const metadata = this.createMetadata();
        await writer.writeMetadata(metadata);
        
        console.log(`Generating tiles for zoom levels ${this.options.minZoom} to ${this.options.maxZoom}`);
        
        let totalTiles = 0;
        
        try {
            for (let zoom = this.options.minZoom; zoom <= this.options.maxZoom; zoom++) {
                console.log(`Processing zoom level ${zoom}`);
                
                const bounds = this.calculateTileBounds(zoom);
                const tilesAtZoom = (bounds.maxX - bounds.minX) * (bounds.maxY - bounds.minY);
                console.log(`  Tiles at zoom ${zoom}: ${tilesAtZoom}`);
                
                for (let tileY = bounds.minY; tileY < bounds.maxY; tileY++) {
                    for (let tileX = bounds.minX; tileX < bounds.maxX; tileX++) {
                        const tileData = await this.extractTile(tileX, tileY, zoom);
                        
                        const coord = { x: tileX, y: tileY, z: zoom };
                        await writer.writeTile(coord, tileData);
                        
                        totalTiles++;
                        
                        if (totalTiles % 100 === 0) {
                            process.stdout.write('.');
                        }
                    }
                }
                console.log(); // New line after progress dots
            }
        } finally {
            await writer.close();
        }
        
        console.log(`Successfully created MBTiles file with ${totalTiles} tiles`);
        console.log(`Output: ${this.options.output}`);
    }
}

async function validateInputFile(inputPath) {
    try {
        await fs.access(inputPath);
    } catch (error) {
        throw new Error(`Input file does not exist: ${inputPath}`);
    }
    
    const ext = path.extname(inputPath).toLowerCase();
    if (!['.tiff', '.tif'].includes(ext)) {
        throw new Error('Input file must be a TIFF or TIF file');
    }
}

function validateZoomLevels(minZoom, maxZoom) {
    if (minZoom < 0 || minZoom > 25 || maxZoom < 0 || maxZoom > 25) {
        throw new Error('Zoom levels must be between 0 and 25');
    }
    
    if (minZoom > maxZoom) {
        throw new Error('Minimum zoom level must be less than or equal to maximum zoom level');
    }
}

async function main() {
    const program = new Command();
    
    program
        .name('tiff2mbtiles')
        .description('Convert TIFF/TIF files to MBTiles format')
        .version('1.0.0')
        .requiredOption('-i, --input <path>', 'Input TIFF/TIF file path')
        .requiredOption('-o, --output <path>', 'Output MBTiles file path')
        .option('--min-zoom <number>', 'Minimum zoom level (0-25)', '0')
        .option('--max-zoom <number>', 'Maximum zoom level (0-25)', '18')
        .option('--dpi <number>', 'DPI quality for output tiles', '256')
        .option('--tile-size <number>', 'Tile size in pixels', '256')
        .option('--name <string>', 'Name for the tileset', 'converted_tiff')
        .option('--description <string>', 'Description for the tileset', 'Converted from TIFF');

    program.parse();
    const options = program.opts();
    
    // Convert string options to numbers
    options.minZoom = parseInt(options.minZoom);
    options.maxZoom = parseInt(options.maxZoom);
    options.dpi = parseInt(options.dpi);
    options.tileSize = parseInt(options.tileSize);
    
    try {
        // Validate inputs
        await validateInputFile(options.input);
        validateZoomLevels(options.minZoom, options.maxZoom);
        
        // Convert the file
        const converter = new TiffToMBTilesConverter(options);
        await converter.convert();
        
    } catch (error) {
        console.error('Error:', error.message);
        process.exit(1);
    }
}

// Handle unhandled promise rejections
process.on('unhandledRejection', (reason, promise) => {
    console.error('Unhandled Rejection at:', promise, 'reason:', reason);
    process.exit(1);
});

// Handle uncaught exceptions
process.on('uncaughtException', (error) => {
    console.error('Uncaught Exception:', error);
    process.exit(1);
});

if (require.main === module) {
    main();
}

module.exports = { TiffToMBTilesConverter, MBTilesWriter };