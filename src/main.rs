use clap::{Parser, Subcommand};

mod error;
mod geo;
mod journey;
mod nominatim;
mod peak;
mod tile;

use std::path::PathBuf;

use snafu::ResultExt;

use error::*;
use geo::LatLon;
use journey::Journey;

#[derive(Parser)]
#[command(name = "peakbagger")]
struct Cli {
    #[arg(long)]
    no_geocode: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    #[command(allow_negative_numbers = true)]
    Init {
        lat: f64,
        lon: f64,
    },
    Bag {
        number: u32,
    },
    Next,
}

fn main() {
    if let Err(e) = run() {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

fn peaks_path() -> Result<PathBuf> {
    let home = std::env::var("HOME").map_err(|_| Error::HomeDirNotFound)?;
    let dir = PathBuf::from(home).join(".config/peakbagger");
    std::fs::create_dir_all(&dir).context(CreateConfigDirSnafu { path: &dir })?;
    Ok(dir.join("peaks.tsv"))
}

fn run() -> Result {
    let cli = Cli::parse();
    let path = peaks_path()?;

    match cli.command {
        Command::Init { lat, lon } => init(&path, lat, lon, &cli),
        Command::Bag { number } => bag(&path, number, &cli),
        Command::Next => next(&path),
    }
}

fn init(path: &std::path::Path, lat: f64, lon: f64, cli: &Cli) -> Result {
    let pos = LatLon::new(lat, lon);

    let mut cache = tile::TileCache::new()?;
    let elevation = cache.elevation_at(pos)?.unwrap_or(0);

    let location = if cli.no_geocode {
        String::new()
    } else {
        nominatim::reverse_geocode(pos)?
    };

    let journey = Journey::create(path, elevation, pos, location)?;
    let target = journey.current_target()?;

    println!(
        "peak #{}: {}m at {}, {}",
        target.number, target.elevation, target.pos, target.location
    );

    Ok(())
}

fn bag(path: &std::path::Path, number: u32, cli: &Cli) -> Result {
    let mut journey = Journey::load(path)?;

    journey.bag(number)?;

    let min_elevation = journey.last_bagged_elevation();
    let origin = journey.peaks.first().unwrap().pos;

    let mut cache = tile::TileCache::new()?;
    let candidate = peak::find_next_peak(&mut cache, origin, min_elevation)?;

    let location = if cli.no_geocode {
        String::new()
    } else {
        nominatim::reverse_geocode(candidate.pos)?
    };

    journey.add_peak(
        candidate.elevation,
        candidate.distance_km,
        candidate.pos,
        location,
    );
    journey.write()?;

    let target = journey.current_target()?;

    eprintln!();
    println!(
        "bagged peak #{number}! next peak #{}: {}m at {} ({:.1} km away), {}",
        target.number, target.elevation, target.pos, candidate.distance_km, target.location
    );
    println!(
        "https://www.google.com/maps?q={:.6},{:.6}",
        target.pos.lat, target.pos.lon
    );

    Ok(())
}

fn next(path: &std::path::Path) -> Result {
    let journey = Journey::load(path)?;
    let target = journey.current_target()?;

    println!(
        "peak #{}: {}m at {}, {}",
        target.number, target.elevation, target.pos, target.location
    );

    Ok(())
}
