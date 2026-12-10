//! Catalog administration CLI: seed ingredients, append prices.

use chrono::DateTime;
use clap::{Parser, Subcommand};
use common_config::AppConfig;
use mealprep::repositories::sqlx::SqlxRepositories;
use mealprep_domain::{
    Idr, Ingredient, IngredientCategory, IngredientPrice, IngredientRepository, Unit,
};
use sqlx::postgres::PgPoolOptions;
use uuid::Uuid;

#[derive(Parser)]
#[command(name = "admin", about = "Meal-prep catalog administration")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Insert the starter ingredient catalog (idempotent).
    SeedIngredients,
    /// Append a price for an ingredient, looked up by name.
    AddPrice {
        #[arg(long)]
        name: String,
        #[arg(long)]
        price_idr: i64,
        /// RFC3339 timestamp, e.g. 2026-12-09T00:00:00Z
        #[arg(long)]
        effective_from: String,
    },
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let _ = dotenvy::dotenv();
    let cli = Cli::parse();
    let config = AppConfig::from_env()?;
    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&config.database_url)
        .await?;
    let repo = SqlxRepositories::new(pool);

    match cli.command {
        Command::SeedIngredients => {
            let starters = [
                (
                    "00000000-0000-0000-0000-000000000001",
                    "bayam",
                    IngredientCategory::Vegetable,
                    Unit::Gram,
                ),
                (
                    "00000000-0000-0000-0000-000000000007",
                    "ayam",
                    IngredientCategory::Protein,
                    Unit::Gram,
                ),
                (
                    "00000000-0000-0000-0000-000000000008",
                    "telur",
                    IngredientCategory::Protein,
                    Unit::Piece,
                ),
            ];
            for (id, name, category, unit) in starters {
                repo.insert_ingredient(&Ingredient {
                    id: Uuid::parse_str(id)?,
                    name: name.to_owned(),
                    category,
                    unit,
                    available: true,
                    region: "id".to_owned(),
                })
                .await?;
            }
            println!("seeded {} ingredients", starters.len());
        }
        Command::AddPrice {
            name,
            price_idr,
            effective_from,
        } => {
            let price = Idr::try_from(price_idr)?;
            let effective_from = DateTime::parse_from_rfc3339(&effective_from)?.naive_utc();
            let ingredients = repo.list_ingredients().await?;
            let ingredient = ingredients.iter().find(|i| i.name == name).ok_or_else(|| {
                std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    format!("no ingredient named {name:?}"),
                )
            })?;
            repo.insert_price(&IngredientPrice {
                id: Uuid::new_v4(),
                ingredient_id: ingredient.id,
                price,
                effective_from,
            })
            .await?;
            println!("added price {} for {}", price.as_i64(), ingredient.name);
        }
    }
    Ok(())
}
