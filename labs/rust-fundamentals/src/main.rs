use std::process::ExitCode;

use clap::Parser;
use rust_fundamentals::lessons::{self, ALL};

#[derive(Parser)]
#[command(name = "rust-fundamentals", about = "Run one Rust fundamentals lesson")]
struct Cli {
    /// Lesson to run; omit to list them
    lesson: Option<String>,
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    let Some(lesson) = cli.lesson.as_deref() else {
        println!("lessons: {}", ALL.join(", "));
        return ExitCode::SUCCESS;
    };
    match lesson {
        "variables" => println!("{:?}", lessons::variables::run()),
        "control_flow" => println!("{:?}", lessons::control_flow::run()),
        "structs_enums" => println!("{:?}", lessons::structs_enums::run()),
        "ownership" => println!("{:?}", lessons::ownership::run()),
        "borrowing" => println!("{:?}", lessons::borrowing::run()),
        "lifetimes" => println!("{:?}", lessons::lifetimes::run()),
        "errors" => println!("{:?}", lessons::errors::run()),
        "traits_generics" => println!("{:?}", lessons::traits_generics::run()),
        "iterators_closures" => println!("{:?}", lessons::iterators_closures::run()),
        "modules_crates" => println!("{:?}", lessons::modules_crates::run()),
        "threads" => println!("{:?}", lessons::threads::run()),
        "arc_mutex" => println!("{:?}", lessons::arc_mutex::run()),
        "async_tokio" => println!("{:?}", lessons::async_tokio::run().await),
        other => {
            eprintln!("unknown lesson {other:?}; available: {}", ALL.join(", "));
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}
