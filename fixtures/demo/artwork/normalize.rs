//! Art-authoring utility only: match src/media.rs's still-PNG storage encoding.
//! Usage: demo-png < input.png > normalized.png (trusted renderer input).

use std::io::{Cursor, Read, Write};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut input = Vec::new();
    std::io::stdin().lock().read_to_end(&mut input)?;
    let mut decoder = png::Decoder::new(Cursor::new(input));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info()?;
    let mut encoder = png::Encoder::new(
        std::io::stdout().lock(),
        reader.info().width,
        reader.info().height,
    );
    let (color, depth) = reader.output_color_type();
    encoder.set_color(color);
    encoder.set_depth(depth);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header()?;
    let mut stream = writer.stream_writer()?;
    while let Some(row) = reader.next_row()? {
        stream.write_all(row.data())?;
    }
    reader.finish()?;
    stream.finish()?;
    writer.finish()?;
    Ok(())
}
