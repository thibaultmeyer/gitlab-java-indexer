use std::sync::OnceLock;

use regex::Regex;

/// Extracts all fully qualified class names (classes, records, interfaces, and enums,
/// including nested types) from a Java source file.
pub fn extract_all(source: &str) -> Vec<String> {
    // Compile each regular expression only once.
    static PKG_RE: OnceLock<Regex> = OnceLock::new();
    static TYPE_RE: OnceLock<Regex> = OnceLock::new();

    let pkg_re = PKG_RE.get_or_init(|| Regex::new(r"(?m)^\s*package\s+([a-zA-Z0-9_.]+)\s*;").unwrap());

    // Match optional modifiers followed by a class, interface, enum, or record declaration (including @interface).
    let type_re = TYPE_RE.get_or_init(|| {
        Regex::new(
            r"\b(?:(?:public|protected|private|abstract|static|final|sealed|non-sealed|strictfp)\s+)*(?:@?interface|class|enum|record)\s+([a-zA-Z_$][a-zA-Z0-9_$]*)",
        )
        .unwrap()
    });

    // 1. Strip comments and string literals to avoid false positives.
    let cleaned = strip_comments_and_strings(source);

    // 2. Extract the package name, if present.
    let package_prefix = pkg_re
        .captures(&cleaned)
        .and_then(|cap| cap.get(1))
        .map(|m| m.as_str().to_string());

    // 3. Track brace depth to handle nested types.
    let mut fqcns = Vec::new();
    // Active type stack: (type name, brace depth at declaration).
    let mut type_stack: Vec<(String, usize)> = Vec::new();
    let mut brace_depth: usize = 0;

    // Split around braces to track scope.
    for segment in cleaned.split_inclusive(&['{', '}'][..]) {
        // Find type declarations in this segment before its brace.
        for cap in type_re.captures_iter(segment) {
            if let Some(name_match) = cap.get(1) {
                let type_name = name_match.as_str();

                // Build the relative name (e.g., "Outer$Inner").
                let relative_name = if type_stack.is_empty() {
                    type_name.to_string()
                } else {
                    let parents: Vec<&str> = type_stack.iter().map(|(n, _)| n.as_str()).collect();
                    format!("{}${}", parents.join("$"), type_name)
                };

                // Prefix the package name, if present.
                let fqcn = match &package_prefix {
                    Some(pkg) => format!("{}.{}", pkg, relative_name),
                    None => relative_name,
                };

                fqcns.push(fqcn);
                type_stack.push((type_name.to_string(), brace_depth));
            }
        }

        // Update the brace depth at the end of the segment.
        if segment.ends_with('{') {
            brace_depth += 1;
        } else if segment.ends_with('}') {
            brace_depth = brace_depth.saturating_sub(1);
            // Pop types whose declaration scopes have been closed.
            while let Some(&(_, decl_depth)) = type_stack.last() {
                if brace_depth <= decl_depth {
                    type_stack.pop();
                } else {
                    break;
                }
            }
        }
    }

    fqcns
}

/// Replaces comments (`//`, `/* */`) and string/character literals with spaces,
/// while preserving braces and newline positions.
fn strip_comments_and_strings(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut chars = src.chars().peekable();

    while let Some(c) = chars.next() {
        match c {
            // Single-line comment.
            '/' if chars.peek() == Some(&'/') => {
                chars.next();
                for nc in chars.by_ref() {
                    if nc == '\n' {
                        out.push('\n');
                        break;
                    }
                }
            }
            // Block comment.
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                while let Some(nc) = chars.next() {
                    if nc == '*' && chars.peek() == Some(&'/') {
                        chars.next();
                        break;
                    }
                    if nc == '\n' {
                        out.push('\n');
                    }
                }
            }
            // String literal, including text blocks (`"""..."""`).
            '"' => {
                out.push(' ');
                while let Some(nc) = chars.next() {
                    if nc == '\\' {
                        chars.next(); // Skip the escaped character.
                    } else if nc == '"' {
                        break;
                    }
                }
            }
            // Character literal.
            '\'' => {
                out.push(' ');
                while let Some(nc) = chars.next() {
                    if nc == '\\' {
                        chars.next();
                    } else if nc == '\'' {
                        break;
                    }
                }
            }
            _ => out.push(c),
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_java_types() {
        let java_code = r#"
            package com.toto.a.b.c;

            import java.util.List;

            // public class CommentedOut {}
            /* interface BlockCommented {} */
            public sealed class StringUtils permits SubUtils {
            private static final String FAKE = "class FakeInString {}";

            public record Point(int x, int y) {}

            public enum Status {
            OK, KO;

            public interface Callback {
            void call();
            }
            }
            }

            class PackagePrivateHelper {}
            "#;

        let result = extract_all(java_code);
        assert_eq!(
            result,
            vec![
                "com.toto.a.b.c.StringUtils",
                "com.toto.a.b.c.StringUtils$Point",
                "com.toto.a.b.c.StringUtils$Status",
                "com.toto.a.b.c.StringUtils$Status$Callback",
                "com.toto.a.b.c.PackagePrivateHelper",
            ]
        );
    }
}
