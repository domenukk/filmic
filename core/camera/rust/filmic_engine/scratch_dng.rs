use std::fs::File;
use tiff::decoder::{Decoder, DecodingResult};

fn main() {
    let mut file = File::open("test_data/dngs/sample1.dng").unwrap();
    let mut decoder = Decoder::new(file).unwrap();
    
    let (width, height) = decoder.dimensions().unwrap();
    let color_type = decoder.colortype().unwrap();
    println!("Width: {}, Height: {}", width, height);
    println!("Color Type: {:?}", color_type);
    
    match decoder.read_image() {
        Ok(res) => match res {
            DecodingResult::U8(data) => println!("Decoded U8, len: {}", data.len()),
            DecodingResult::U16(data) => println!("Decoded U16, len: {}", data.len()),
            DecodingResult::U32(data) => println!("Decoded U32, len: {}", data.len()),
            DecodingResult::U64(data) => println!("Decoded U64, len: {}", data.len()),
            DecodingResult::F32(data) => println!("Decoded F32, len: {}", data.len()),
            DecodingResult::F64(data) => println!("Decoded F64, len: {}", data.len()),
            DecodingResult::I8(data) => println!("Decoded I8, len: {}", data.len()),
            DecodingResult::I16(data) => println!("Decoded I16, len: {}", data.len()),
            DecodingResult::I32(data) => println!("Decoded I32, len: {}", data.len()),
            DecodingResult::I64(data) => println!("Decoded I64, len: {}", data.len()),
        },
        Err(e) => println!("Failed to read image: {:?}", e),
    }
}
