# Convert MBTiles - Node.js Implementation

Proyek Node.js untuk mengkonversi file TIFF/TIF menjadi format MBTiles menggunakan Sharp dan SQLite3.

## Struktur Proyek

```
convert-mbtiles/
├── build.js             # Script utama konversi
├── package.json         # Dependencies dan scripts
├── pnpm-lock.yaml      # Lock file untuk pnpm
├── .nvmrc              # Node.js version
└── README.md           # Dokumentasi ini
```

## Persyaratan Sistem

- Node.js (versi 16 atau lebih baru)
- pnpm (package manager)
- Platform: macOS, Linux, Windows

## Dependencies

- `sharp` - High-performance image processing
- `sqlite3` - SQLite database operations
- `commander` - Command line interface
- `sqlite` - Promise-based SQLite wrapper

## Instalasi

```bash
# Clone atau download project
cd convert-mbtiles

# Install dependencies
pnpm install

# Approve build scripts untuk native modules
pnpm approve-builds sharp sqlite3
```

## Penggunaan

### Command Line Interface

```bash
node build.js --input input.tif --output output.mbtiles [options]
```

### Parameter Wajib
- `--input, -i`: Path ke file TIFF input
- `--output, -o`: Path ke file MBTiles output

### Parameter Opsional
- `--min-zoom`: Level zoom minimum (default: 0)
- `--max-zoom`: Level zoom maksimum (default: 18)
- `--dpi`: DPI untuk tile generation (default: 256)
- `--tile-size`: Ukuran tile dalam pixel (default: 256)
- `--name`: Nama untuk metadata map (default: 'converted_tiff')
- `--description`: Deskripsi untuk metadata map (default: 'Converted from TIFF')

### Contoh Penggunaan

```bash
# Konversi basic
node build.js --input map.tif --output map.mbtiles

# Konversi dengan custom settings
node build.js --input satellite.tif --output satellite.mbtiles --min-zoom 5 --max-zoom 18 --tile-size 512 --name "Satellite Map" --description "High resolution satellite imagery"

# Konversi dengan DPI tinggi
node build.js --input aerial.tif --output aerial.mbtiles --dpi 300 --tile-size 512
```

## Workflow Konversi

### 1. Persiapan Input
- Pastikan file TIFF/TIF tersedia
- Verifikasi format dan ukuran file
- Tentukan level zoom yang diinginkan

### 2. Proses Konversi

#### Workflow Node.js:
1. **Argument Parsing** - Parse dan validasi command line arguments
2. **File Validation** - Cek keberadaan dan format input file
3. **Image Loading** - Load image menggunakan Sharp dengan metadata
4. **Database Setup** - Inisialisasi MBTiles database dengan schema
5. **Metadata Writing** - Tulis metadata map ke database
6. **Tile Calculation** - Hitung bounds dan jumlah tiles per zoom level
7. **Tile Extraction** - Extract dan resize tiles untuk setiap koordinat
8. **Database Writing** - Simpan tiles ke database dengan koordinat TMS
9. **Progress Tracking** - Monitor progress dengan dots indicator

### 3. Output
- File MBTiles yang kompatibel dengan standar MBTiles
- Metadata yang lengkap (nama, deskripsi, bounds, dll)
- Tiles yang dioptimasi untuk berbagai zoom level

## Fitur Implementasi

| Fitur | Status | Keterangan |
|-------|--------|------------|
| TIFF Processing | ✅ | Support berbagai format TIFF |
| MBTiles Output | ✅ | Compatible dengan standar MBTiles |
| Multiple Zoom Levels | ✅ | Zoom 0-25 |
| Custom Tile Size | ✅ | 256px, 512px, atau custom |
| Progress Tracking | ✅ | Dots indicator setiap 100 tiles |
| Error Handling | ✅ | Comprehensive error handling |
| Metadata Support | ✅ | Name, description, bounds, dll |
| Cross-platform | ✅ | macOS, Linux, Windows |

## Troubleshooting

### Installation Issues

**Sharp Module Error:**
```bash
# Reinstall sharp dengan platform specific
pnpm remove sharp
SHARP_PLATFORM=darwin SHARP_ARCH=arm64 pnpm add sharp
pnpm approve-builds sharp
```

**SQLite3 Module Error:**
```bash
# Rebuild sqlite3
pnpm remove sqlite3
pnpm add sqlite3
pnpm approve-builds sqlite3
```

**NPM Issues:**
```bash
# Gunakan pnpm instead of npm
npm install -g pnpm
pnpm install
```

### Runtime Issues

**Memory Limit:**
```bash
# Increase Node.js heap size
node --max-old-space-size=4096 build.js [options]
```

**Input File Issues:**
- Pastikan file TIFF valid dan readable
- Check file extension (.tif atau .tiff)
- Verify file permissions

**Output Issues:**
- Pastikan directory output exists dan writable
- Check disk space availability
- Verify write permissions

**Performance Issues:**
- Kurangi max-zoom untuk file besar
- Gunakan tile-size yang lebih kecil
- Monitor memory usage

## Contoh Lengkap

### Konversi Peta Topografi
```bash
node build.js \
  --input topographic.tif \
  --output topographic.mbtiles \
  --min-zoom 0 \
  --max-zoom 15 \
  --tile-size 256 \
  --name "Topographic Map" \
  --description "Detailed topographic map data"
```

### Konversi Citra Satelit
```bash
node build.js \
  --input satellite.tif \
  --output satellite.mbtiles \
  --min-zoom 5 \
  --max-zoom 18 \
  --tile-size 512 \
  --dpi 300 \
  --name "Satellite Imagery" \
  --description "High resolution satellite imagery"
```

### Konversi untuk Web Mapping
```bash
node build.js \
  --input webmap.tif \
  --output webmap.mbtiles \
  --min-zoom 0 \
  --max-zoom 12 \
  --tile-size 256 \
  --name "Web Map" \
  --description "Optimized for web mapping applications"
```

## Performance Tips

1. **Storage**: Gunakan SSD untuk I/O yang lebih cepat
2. **Memory**: Increase Node.js heap size untuk file besar
3. **Zoom Levels**: Sesuaikan dengan kebutuhan aplikasi
4. **Tile Size**: 256px untuk web, 512px untuk high-DPI
5. **File Size**: Compress TIFF input jika memungkinkan
6. **Monitoring**: Watch memory usage selama konversi

## Technical Details

### MBTiles Format
- SQLite database dengan schema khusus
- Tiles disimpan sebagai PNG dengan kompresi
- Menggunakan TMS (Tile Map Service) coordinate system
- Metadata tersimpan dalam tabel terpisah

### Image Processing
- Sharp library untuk high-performance processing
- Lanczos3 kernel untuk resampling berkualitas tinggi
- PNG output dengan adaptive filtering
- Support untuk transparency dan alpha channel

### Coordinate System
- Input: XYZ coordinate system
- Output: TMS coordinate system (Y-axis flipped)
- Zoom level 0 = 1 tile, level n = 4^n tiles

## Lisensi

Proyek ini tersedia untuk pembelajaran dan pengembangan.