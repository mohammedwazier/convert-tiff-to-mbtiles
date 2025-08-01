use anyhow::{Context, Result};
use clap::Parser;
use image::{DynamicImage, ImageFormat};
use indicatif::{ProgressBar, ProgressStyle};
use rayon::prelude::*;
use rusqlite::{params, Connection};
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};

#[derive(Parser)]
#[command(name = "tiff2mbtiles")]
#[command(about = "Convert TIFF files to MBTiles format")]
struct Args {
    /// Input TIFF file path
    #[arg(short, long)]
    input: String,

    /// Output MBTiles file path
    #[arg(short, long)]
    output: String,

    /// Minimum zoom level
    #[arg(long, default_value = "0")]
    min_zoom: u8,

    /// Maximum zoom level
    #[arg(long, default_value = "18")]
    max_zoom: u8,

    /// Tile size in pixels
    #[arg(long, default_value = "256")]
    tile_size: u32,

    /// Map name for metadata
    #[arg(long, default_value = "converted_tiff")]
    name: String,

    /// Map description for metadata
    #[arg(long, default_value = "Converted from TIFF")]
    description: String,

    /// Number of threads for parallel processing
    #[arg(long)]
    threads: Option<usize>,
}

struct MBTilesWriter {
    conn: Arc<Mutex<Connection>>,
}

impl MBTilesWriter {
    fn new(path: &str) -> Result<Self> {
        // Remove existing file if it exists
        if Path::new(path).exists() {
            fs::remove_file(path).context("Failed to remove existing MBTiles file")?;
        }

        let conn = Connection::open(path).context("Failed to create MBTiles database")?;
        
        // Enable WAL mode for better performance
        conn.execute_batch("PRAGMA journal_mode=WAL")
            .context("Failed to set WAL mode")?;
        
        // Optimize SQLite settings for performance
        conn.execute_batch("PRAGMA synchronous=OFF")
            .context("Failed to set synchronous mode")?;
        conn.execute_batch("PRAGMA cache_size=50000")
            .context("Failed to set cache size")?;
        conn.execute_batch("PRAGMA temp_store=memory")
            .context("Failed to set temp store")?;
        conn.execute_batch("PRAGMA mmap_size=268435456")
            .context("Failed to set mmap size")?;
        conn.execute_batch("PRAGMA page_size=65536")
            .context("Failed to set page size")?;

        // Create MBTiles schema
        conn.execute(
            "CREATE TABLE metadata (name text, value text)",
            [],
        ).context("Failed to create metadata table")?;

        conn.execute(
            "CREATE TABLE tiles (zoom_level integer, tile_column integer, tile_row integer, tile_data blob)",
            [],
        ).context("Failed to create tiles table")?;

        conn.execute(
            "CREATE UNIQUE INDEX tile_index on tiles (zoom_level, tile_column, tile_row)",
            [],
        ).context("Failed to create tile index")?;

        Ok(MBTilesWriter {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    fn write_metadata(&self, args: &Args, bounds: (f64, f64, f64, f64)) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let tx = conn.unchecked_transaction().context("Failed to start transaction")?;

        // Create longer-lived bindings for string values
        let minzoom_str = args.min_zoom.to_string();
        let maxzoom_str = args.max_zoom.to_string();
        let bounds_str = format!("{},{},{},{}", bounds.0, bounds.1, bounds.2, bounds.3);

        let metadata = vec![
            ("name", args.name.as_str()),
            ("description", args.description.as_str()),
            ("version", "1.0.0"),
            ("type", "overlay"),
            ("format", "png"),
            ("minzoom", minzoom_str.as_str()),
            ("maxzoom", maxzoom_str.as_str()),
            ("bounds", bounds_str.as_str()),
        ];

        for (name, value) in metadata {
            tx.execute(
                "INSERT INTO metadata (name, value) VALUES (?1, ?2)",
                params![name, value],
            ).context("Failed to insert metadata")?;
        }

        tx.commit().context("Failed to commit metadata transaction")?;
        Ok(())
    }

    fn write_tiles_batch(&self, tiles: &[(u8, u32, u32, Vec<u8>)]) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let tx = conn.unchecked_transaction().context("Failed to start batch transaction")?;
        
        {
            let mut stmt = tx.prepare(
                "INSERT OR REPLACE INTO tiles (zoom_level, tile_column, tile_row, tile_data) VALUES (?1, ?2, ?3, ?4)"
            ).context("Failed to prepare statement")?;
            
            for (zoom, x, y, tile_data) in tiles {
                // Convert from XYZ to TMS coordinate system (flip Y)
                let tms_y = (1 << zoom) - 1 - y;
                stmt.execute(params![zoom, x, tms_y, tile_data])
                    .context("Failed to insert tile in batch")?;
            }
        }
        
        tx.commit().context("Failed to commit batch transaction")?;
        Ok(())
    }



    fn finalize(&self) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("VACUUM", []).context("Failed to vacuum database")?;
        Ok(())
    }
}

fn load_tiff_image(path: &str) -> Result<DynamicImage> {
    let img = image::open(path)
        .with_context(|| format!("Failed to load TIFF image: {}", path))?;
    Ok(img)
}

fn extract_tile(img: &DynamicImage, x: u32, y: u32, tile_size: u32, zoom_scale: f64) -> Result<Vec<u8>> {
    let scaled_tile_size = (tile_size as f64 / zoom_scale) as u32;
    let crop_x = x * scaled_tile_size;
    let crop_y = y * scaled_tile_size;
    
    // Check bounds
    if crop_x >= img.width() || crop_y >= img.height() {
        // Return empty tile data for out-of-bounds (skip empty tiles)
        return Ok(Vec::new());
    }
    
    let actual_width = std::cmp::min(scaled_tile_size, img.width() - crop_x);
    let actual_height = std::cmp::min(scaled_tile_size, img.height() - crop_y);
    
    // Skip tiles that are too small to be meaningful
    if actual_width < 4 || actual_height < 4 {
        return Ok(Vec::new());
    }
    
    let cropped = img.crop_imm(crop_x, crop_y, actual_width, actual_height);
    
    // Only resize if necessary
    let final_img = if actual_width != tile_size || actual_height != tile_size {
        cropped.resize(tile_size, tile_size, image::imageops::FilterType::Lanczos3)
    } else {
        cropped
    };
    
    // Pre-allocate buffer with estimated size
    let mut buffer = Vec::with_capacity(tile_size as usize * tile_size as usize / 4);
    final_img.write_to(&mut std::io::Cursor::new(&mut buffer), ImageFormat::Png)
        .context("Failed to encode tile as PNG")?;
    
    Ok(buffer)
}

fn calculate_total_tiles(min_zoom: u8, max_zoom: u8, img_width: u32, img_height: u32, tile_size: u32) -> u64 {
    let mut total = 0u64;
    
    for zoom in min_zoom..=max_zoom {
        let zoom_scale = 2.0_f64.powi(zoom as i32);
        let scaled_tile_size = (tile_size as f64 / zoom_scale) as u32;
        
        if scaled_tile_size == 0 {
            continue;
        }
        
        let tiles_x = (img_width + scaled_tile_size - 1) / scaled_tile_size;
        let tiles_y = (img_height + scaled_tile_size - 1) / scaled_tile_size;
        
        total += (tiles_x as u64) * (tiles_y as u64);
    }
    
    total
}

fn main() -> Result<()> {
    env_logger::init();
    
    let args = Args::parse();
    
    // Validate arguments
    if args.min_zoom > args.max_zoom {
        anyhow::bail!("min-zoom cannot be greater than max-zoom");
    }
    
    if args.tile_size == 0 || args.tile_size > 2048 {
        anyhow::bail!("tile-size must be between 1 and 2048 pixels");
    }
    
    // Set thread pool size if specified
    if let Some(threads) = args.threads {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build_global()
            .context("Failed to set thread pool size")?;
    }
    
    println!("Loading TIFF image: {}", args.input);
    let img = load_tiff_image(&args.input)?;
    
    println!("Image dimensions: {}x{}", img.width(), img.height());
    println!("Zoom levels: {} to {}", args.min_zoom, args.max_zoom);
    println!("Tile size: {}px", args.tile_size);
    
    // Calculate bounds (assuming image covers full extent)
    let bounds = (-180.0, -85.0511, 180.0, 85.0511);
    
    println!("Creating MBTiles database: {}", args.output);
    let writer = MBTilesWriter::new(&args.output)?;
    
    // Write metadata
    writer.write_metadata(&args, bounds)?;
    
    // Calculate total tiles for progress tracking
    let total_tiles = calculate_total_tiles(args.min_zoom, args.max_zoom, img.width(), img.height(), args.tile_size);
    
    println!("Generating {} tiles...", total_tiles);
    
    let progress = ProgressBar::new(total_tiles);
    progress.set_style(
        ProgressStyle::default_bar()
            .template("{spinner:.green} [{elapsed_precise}] [{bar:40.cyan/blue}] {pos}/{len} ({eta})")
            .unwrap()
            .progress_chars("#>-"),
    );
    
    // Generate tiles for each zoom level
    for zoom in args.min_zoom..=args.max_zoom {
        let zoom_scale = 2.0_f64.powi(zoom as i32);
        let scaled_tile_size = (args.tile_size as f64 / zoom_scale) as u32;
        
        if scaled_tile_size == 0 {
            continue;
        }
        
        let tiles_x = (img.width() + scaled_tile_size - 1) / scaled_tile_size;
        let tiles_y = (img.height() + scaled_tile_size - 1) / scaled_tile_size;
        
        println!("Processing zoom level {}: {}x{} tiles", zoom, tiles_x, tiles_y);
        
        // Generate coordinate pairs for this zoom level
        let coords: Vec<(u32, u32)> = (0..tiles_x)
            .flat_map(|x| (0..tiles_y).map(move |y| (x, y)))
            .collect();
        
        // Process tiles in parallel with batching
        // Use larger chunks for better database performance
        let batch_size = 500; // Optimized for better throughput
        let batches = coords.chunks(batch_size);
        
        batches.par_bridge().try_for_each(|chunk| -> Result<()> {
            let mut batch_tiles = Vec::with_capacity(chunk.len());
            
            for &(x, y) in chunk {
                let tile_data = extract_tile(&img, x, y, args.tile_size, zoom_scale)?;
                // Skip empty tiles to save space and processing time
                if !tile_data.is_empty() {
                    batch_tiles.push((zoom, x, y, tile_data));
                }
            }
            
            // Only write batch if there are tiles to write
            if !batch_tiles.is_empty() {
                writer.write_tiles_batch(&batch_tiles)?;
            }
            progress.inc(chunk.len() as u64);
            Ok(())
        })?;
    }
    
    progress.finish_with_message("Tile generation complete!");
    
    println!("Optimizing database...");
    writer.finalize()?;
    
    println!("Conversion complete! Output: {}", args.output);
    
    Ok(())
}