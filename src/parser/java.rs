use std::sync::OnceLock;

use regex::Regex;

/// Extrait tous les FQCNs (class, record, interface, enum, y compris imbriqués) d'un fichier Java.
pub fn extract_all(source: &str) -> Vec<String> {
    // Permet de compiler la regexp qu'une seule fois
    static PKG_RE: OnceLock<Regex> = OnceLock::new();
    static TYPE_RE: OnceLock<Regex> = OnceLock::new();

    let pkg_re = PKG_RE.get_or_init(|| Regex::new(r"(?m)^\s*package\s+([a-zA-Z0-9_.]+)\s*;").unwrap());

    // Détecte les modificateurs optionnels suivis de class, interface, enum ou record (y compris @interface)
    let type_re = TYPE_RE.get_or_init(|| {
        Regex::new(
            r"\b(?:(?:public|protected|private|abstract|static|final|sealed|non-sealed|strictfp)\s+)*(?:@?interface|class|enum|record)\s+([a-zA-Z_$][a-zA-Z0-9_$]*)",
        )
        .unwrap()
    });

    // 1. Nettoyer les commentaires et chaînes pour éviter les faux positifs
    let cleaned = strip_comments_and_strings(source);

    // 2. Extraire le nom du package (s'il existe)
    let package_prefix = pkg_re
        .captures(&cleaned)
        .and_then(|cap| cap.get(1))
        .map(|m| m.as_str().to_string());

    // 3. Parcourir le code en suivant la profondeur des accolades pour gérer les classes imbriquées
    let mut fqcns = Vec::new();
    // Pile des types actifs : (nom_du_type, profondeur_accolade_a_la_declaration)
    let mut type_stack: Vec<(String, usize)> = Vec::new();
    let mut brace_depth: usize = 0;

    // On découpe le texte autour des accolades pour suivre la portée (scope)
    for segment in cleaned.split_inclusive(&['{', '}'][..]) {
        // Chercher toutes les déclarations de types dans ce segment avant l'accolade
        for cap in type_re.captures_iter(segment) {
            if let Some(name_match) = cap.get(1) {
                let type_name = name_match.as_str();

                // Construire le nom relatif (ex: "Outer$Inner")
                let relative_name = if type_stack.is_empty() {
                    type_name.to_string()
                } else {
                    let parents: Vec<&str> = type_stack.iter().map(|(n, _)| n.as_str()).collect();
                    format!("{}${}", parents.join("$"), type_name)
                };

                // Ajouter le package si présent
                let fqcn = match &package_prefix {
                    Some(pkg) => format!("{}.{}", pkg, relative_name),
                    None => relative_name,
                };

                fqcns.push(fqcn);
                type_stack.push((type_name.to_string(), brace_depth));
            }
        }

        // Mettre à jour la profondeur d'accolades à la fin du segment
        if segment.ends_with('{') {
            brace_depth += 1;
        } else if segment.ends_with('}') {
            brace_depth = brace_depth.saturating_sub(1);
            // Si on referme l'accolade d'un type déclaré, on le dépile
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

/// Remplace le contenu des commentaires (//, /* */) et des chaînes ("...", '...') par des espaces
/// tout en conservant la structure des accolades et des retours à la ligne.
fn strip_comments_and_strings(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut chars = src.chars().peekable();

    while let Some(c) = chars.next() {
        match c {
            // Commentaire sur une ligne //
            '/' if chars.peek() == Some(&'/') => {
                chars.next();
                for nc in chars.by_ref() {
                    if nc == '\n' {
                        out.push('\n');
                        break;
                    }
                }
            }
            // Commentaire multi-lignes /* ... */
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
            // Chaîne de caractères "..." (y compris text blocks """...""")
            '"' => {
                out.push(' ');
                while let Some(nc) = chars.next() {
                    if nc == '\\' {
                        chars.next(); // Ignorer le caractère échappé
                    } else if nc == '"' {
                        break;
                    }
                }
            }
            // Littéral caractère '.'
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
