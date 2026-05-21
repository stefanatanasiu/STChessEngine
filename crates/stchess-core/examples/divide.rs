use stchess_core::{divide, perft, Position};
use std::env;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if args.len() < 2 {
        eprintln!("usage: cargo run -p stchess-core --example divide -- '<fen|startpos>' <depth>");
        std::process::exit(2);
    }

    let depth = args.last().expect("len checked").parse::<u32>()?;
    let fen = args[..args.len() - 1].join(" ");
    let position = Position::from_fen(&fen)?;

    for (chess_move, nodes) in divide(&position, depth)? {
        println!("{}: {}", chess_move.uci(), nodes);
    }
    println!("Nodes searched: {}", perft(&position, depth));
    Ok(())
}
