//! 文本分块与哈希。移植自 RAGStore.chunk/chunkMarkdown/hash。

pub const PIPELINE_VERSION: &str = "2";

pub fn hash(text: &str) -> String {
    blake3::hash(text.as_bytes()).to_hex().to_string()
}

fn char_split(text: &str, size: usize, overlap: usize) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut result = Vec::new();
    let mut start = 0;
    while start < chars.len() {
        let end = (start + size).min(chars.len());
        result.push(chars[start..end].iter().collect());
        if end == chars.len() {
            break;
        }
        start = (start + size - overlap).max(start + 1);
    }
    result
}

pub fn chunk(text: &str, size: usize, overlap: usize) -> Vec<String> {
    let cleaned = text.trim();
    if cleaned.is_empty() {
        return Vec::new();
    }
    if cleaned.chars().count() <= size {
        return vec![cleaned.to_string()];
    }
    char_split(cleaned, size, overlap)
}

pub fn chunk_default(text: &str) -> Vec<String> {
    chunk(text, 800, 120)
}

pub fn chunk_markdown_default(text: &str) -> Vec<String> {
    chunk_markdown(text, 800, 120)
}

pub fn chunk_markdown(text: &str, size: usize, overlap: usize) -> Vec<String> {
    let cleaned = text.trim();
    if cleaned.is_empty() {
        return Vec::new();
    }
    let mut sections: Vec<String> = Vec::new();
    let mut buffer: Vec<&str> = Vec::new();
    for line in cleaned.split('\n') {
        if line.trim_start().starts_with('#') && !buffer.is_empty() {
            let section = buffer.join("\n");
            let s = section.trim();
            if !s.is_empty() {
                sections.push(s.to_string());
            }
            buffer.clear();
        }
        buffer.push(line);
    }
    if !buffer.is_empty() {
        let section = buffer.join("\n");
        let s = section.trim();
        if !s.is_empty() {
            sections.push(s.to_string());
        }
    }

    let mut result = Vec::new();
    for section in sections {
        if section.chars().count() > size {
            result.extend(char_split(&section, size, overlap));
        } else if !section.is_empty() {
            result.push(section);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn markdown_splits_by_heading() {
        let md = "# A\ncontent a\n# B\ncontent b";
        let out = chunk_markdown_default(md);
        assert_eq!(out.len(), 2);
        assert!(out[0].starts_with("# A"));
        assert!(out[1].starts_with("# B"));
    }
    #[test]
    fn long_text_split() {
        let text = "字".repeat(2000);
        let out = chunk_default(&text);
        assert!(out.len() > 1);
    }
}
