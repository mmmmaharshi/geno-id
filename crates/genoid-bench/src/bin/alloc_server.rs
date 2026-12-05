use genoid::{dbkey_layout, serve_counter_allocator, FileStore, InMemoryCounterAllocator};
use std::net::TcpListener;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 3 {
        eprintln!("usage: alloc_server <store-path> <bind-addr>");
        std::process::exit(2);
    }
    let alloc = Arc::new(
        InMemoryCounterAllocator::new(&dbkey_layout(), FileStore::new(&args[1]))
            .expect("allocator store"),
    );
    let listener = TcpListener::bind(&args[2]).expect("bind");
    eprintln!(
        "alloc_server listening on {}",
        listener.local_addr().unwrap()
    );
    serve_counter_allocator(listener, alloc, Arc::new(AtomicBool::new(false)));
}
