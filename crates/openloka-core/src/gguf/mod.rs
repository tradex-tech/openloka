pub mod parser;

pub use parser::{
    parse_gguf_file, parse_gguf_reader, read_gguf_chat_template, read_gguf_chat_template_reader,
};
