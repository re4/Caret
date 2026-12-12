use regex::RegexSet;
use std::sync::LazyLock;

// Ordered, distinctive signatures for extensionless files and pasted buffers.
// Only inspect the first few KB, even for large files or a single long line.
static RULES: LazyLock<(RegexSet, Vec<&str>)> = LazyLock::new(|| {
    let signatures = [
        ("python", r"^#!.*\bpython[0-9.]*\b"),
        ("typescript", r"^#!.*\b(deno|ts-node)\b"),
        ("javascript", r"^#!.*\b(node|bun)\b"),
        ("powershell", r"^#!.*\b(pwsh|powershell)\b"),
        ("shell", r"^#!.*\b(ba|da|z|k|fi)?sh\b"),
        ("ruby", r"^#!.*\bruby\b"),
        ("perl", r"^#!.*\bperl\b"),
        ("php", r"^<\?php|^#!.*\bphp\b"),
        (
            "html",
            r"(?i)^<!doctype\s+html|^<(html|body|head|div|section|script|style)\b",
        ),
        ("xml", r"^<\?xml|^<[A-Za-z][\w:.-]*[\s>/]"),
        ("diff", r"^diff --git |^--- .*\n\+\+\+ "),
        ("latex", r"^\\(documentclass|usepackage|begin)\b"),
        (
            "json",
            r#"^\s*(\[\s*)?\{\s*"[^"]+"\s*:|^\[\s*("|\d|true|false|null)"#,
        ),
        ("dockerfile", r"(?m)^FROM\s+[\w./:-]+"),
        ("bat", r"(?im)^@?echo off|^@?setlocal\b"),
        (
            "powershell",
            r"(?im)^\s*(param\(|function\s+\w+-\w+|(?:Get|Set|New|Write|Import)-\w+)",
        ),
        (
            "rust",
            r"(?m)^\s*(pub(\([^)]*\))?\s+)?((async |unsafe )?fn\s+\w+|use\s+\w+::|impl\b|mod\s+\w+;)|\b(println|vec)!\(",
        ),
        (
            "go",
            r"(?m)^package \w+\s*$[\s\S]*\b(import|func)\b|^func main\(\)",
        ),
        (
            "cpp",
            r"(?m)^#\s*(include|ifndef|define|pragma)\b|\bstd::|\bint\s+main\s*\(",
        ),
        (
            "csharp",
            r"(?m)^\s*(using\s+[\w.]+;|namespace\s+[\w.]+[;{]?)|Console\.Write",
        ),
        (
            "java",
            r"(?m)^import java[x]?\.|public static void main|System\.out\.",
        ),
        ("kotlin", r"(?m)^\s*(fun\s+\w+\s*\(|data class )"),
        (
            "swift",
            r"(?m)^import (SwiftUI|UIKit|Foundation)|^func \w+\(.*\)\s*->",
        ),
        (
            "python",
            r"(?m)^\s*((async )?def\s+\w+\s*\(|from\s+[\w.]+\s+import\s+|class\s+\w+.*:\s*$|if __name__\s*==|print\()",
        ),
        (
            "typescript",
            r"(?m)^\s*(export\s+)?(interface\s+\w+|type\s+\w+.*=|(const|let|var)\s+\w+\s*:)|\)\s*:\s*(Promise<|number|string|void)",
        ),
        (
            "javascript",
            r"(?m)^\s*(export\s+)?((async )?function\s+\w+|(const|let|var)\s+[\w$]+\s*=|import\s+.*\s+from\b|console\.log\()|=>\s*\{",
        ),
        (
            "sql",
            r"(?i)^(select\b[\s\S]*\bfrom|create (table|view|index)|insert into|update \w+ set|delete from)\b",
        ),
        (
            "css",
            r"(?m)^\s*[.#:]?[\w-]+[^{\n]*\{\s*[\w-]+\s*:\s*[^;]+;",
        ),
        ("markdown", r"(?m)^#{1,6} |^~~~\w+\s*$|^\x60{3}\w+"),
        ("yaml", r"(?m)^([\w.-]+:\s+.*\n\s*)+[\w.-]+:"),
        (
            "toml",
            r#"(?m)^\[\[?[\w.-]+\]\]?\s*\n\s*[\w.-]+\s*=\s*["'\[0-9]"#,
        ),
        ("ini", r"(?m)^\[[^\]]+\]\s*\n[\w.-]+\s*="),
        ("shell", r"(?m)^(export\s+\w+=|set -[euxo]+|if \[)"),
    ];
    let (ids, patterns): (Vec<_>, Vec<_>) = signatures.into_iter().unzip();
    (
        RegexSet::new(patterns).expect("invalid language signature"),
        ids,
    )
});

#[tauri::command]
pub fn detect_language(sample: String) -> Option<&'static str> {
    let text = sample[..sample.floor_char_boundary(sample.len().min(8192))].trim_start();
    let (rules, languages) = &*RULES;
    rules.matches(text).into_iter().next().map(|i| languages[i])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_pasted_code_and_shebangs() {
        for (sample, id) in [
            ("#!/usr/bin/env bash\necho Done", "shell"),
            ("#!/bin/sh\n", "shell"),
            ("#!/usr/bin/python3", "python"),
            ("pub async fn load() -> String {", "rust"),
            ("export type Result<T> = T | null", "typescript"),
            ("const loaded = await fetch(url)", "javascript"),
            ("[package]\nname = \"caret\"", "toml"),
            ("# Chapter 1", "markdown"),
            ("{\"key\": 2}", "json"),
            ("<?xml version=\"1.0\" ?>", "xml"),
            ("using System.Text;", "csharp"),
            ("SELECT * FROM orders", "sql"),
        ] {
            assert_eq!(detect_language(sample.into()), Some(id), "{sample}");
        }
        assert_eq!(detect_language("Just a note".into()), None);
        assert_eq!(detect_language("猫".repeat(8192)), None);
    }
}
