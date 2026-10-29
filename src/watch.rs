//! Filtro de privacidad de la observación de ficheros (M2).
//!
//! Decide si una ruta que `notify` menciona puede llegar a la interfaz.
//! Es lógica pura: no abre ni lee ficheros, solo mira nombres.

#![allow(dead_code)] // lo llamará el adaptador de `notify` (Paso 3)

use std::path::{Component, Path};

/// Extensiones de código y texto que el búho puede comentar (§5.3).
///
/// Quedan fuera los formatos que pueden guardar datos del usuario (`csv`,
/// `log`, `db`, `ipynb`) y `properties`, que suele guardar contraseñas.
/// En minúsculas: la comparación normaliza antes.
const ALLOWED_EXTENSIONS: &[&str] = &[
    "md", "txt", "rst", "adoc", "toml", "json", "yml", "yaml", "xml", "ini", "cfg", "gradle",
    "proto", "rs", "c", "h", "cc", "cpp", "cxx", "hh", "hpp", "hxx", "m", "mm", "asm", "s", "java",
    "kt", "kts", "scala", "groovy", "cs", "fs", "vb", "swift", "dart", "go", "py", "pyi", "rb",
    "php", "pl", "pm", "lua", "r", "jl", "ex", "exs", "erl", "hrl", "sh", "bash", "zsh", "fish",
    "ps1", "psm1", "bat", "cmd", "js", "mjs", "cjs", "jsx", "ts", "tsx", "html", "htm", "css",
    "scss", "sass", "less", "vue", "svelte", "hs", "clj", "cljs", "elm", "ml", "mli", "nim", "zig",
    "v", "sql", "graphql", "gql", "tf", "tfvars",
];

/// Carpetas que nunca se observan (dependencias, compilados, control de versiones).
/// Se comparan nombre completo a nombre completo, nunca por subcadena.
const EXCLUDED_FOLDERS: &[&str] = &[
    ".git",
    "target",
    "node_modules",
    "dist",
    "build",
    ".venv",
    "__pycache__",
    "coverage",
];

/// Extensiones de claves y almacenes de credenciales (§5.4).
const SENSITIVE_EXTENSIONS: &[&str] = &["pem", "key", "pfx", "p12", "kdbx"];

/// Prefijos de nombre que delatan un secreto (§5.4).
const SENSITIVE_NAME_PREFIXES: &[&str] = &[".env", "id_"];

/// Fragmentos de nombre que delatan un secreto (§5.4).
/// Son amplios a propósito: `tokenizer.rs` se descarta como falso positivo aceptado.
const SENSITIVE_NAME_FRAGMENTS: &[&str] = &["secret", "token", "credentials", "password"];

/// Decide si `path` puede llegar a la interfaz, estando dentro de `root`.
///
/// Ante cualquier duda devuelve `false`: §5.1 exige descartar lo que no se
/// puede demostrar que está dentro de la raíz autorizada.
/// `is_symlink` lo aporta el adaptador a partir de los metadatos. Un enlace
/// puede apuntar fuera de la raíz, así que no se sigue.
pub fn is_path_allowed(root: &Path, path: &Path, is_symlink: bool) -> bool {
    if is_symlink {
        return false;
    }
    let Some(names_below_root) = components_below_root(root, path) else {
        return false;
    };
    // Nunca vacío: `components_below_root` ya descarta la propia raíz.
    let Some((file_name, folder_names)) = names_below_root.split_last() else {
        return false;
    };
    let all_folders_allowed = folder_names
        .iter()
        .all(|folder| !EXCLUDED_FOLDERS.contains(&folder.as_str()) && !looks_sensitive(folder));
    all_folders_allowed && is_allowed_file_name(file_name)
}

/// Nombres de la ruta por debajo de `root`, en minúsculas.
///
/// Devuelve `None` si la ruta no está dentro de la raíz, si es la propia raíz,
/// o si contiene `..` o `.`. Comparamos componente a componente: así
/// `proyecto-viejo` no cuenta como «dentro» de `proyecto`.
fn components_below_root(root: &Path, path: &Path) -> Option<Vec<String>> {
    if path
        .components()
        .any(|component| matches!(component, Component::ParentDir | Component::CurDir))
    {
        return None;
    }
    let root_names: Vec<String> = root.components().map(lowercase_component).collect();
    let path_names: Vec<String> = path.components().map(lowercase_component).collect();
    let is_strictly_inside =
        path_names.len() > root_names.len() && path_names[..root_names.len()] == root_names[..];
    if !is_strictly_inside {
        return None;
    }
    Some(path_names[root_names.len()..].to_vec())
}

/// Un componente de ruta en minúsculas. Windows no distingue mayúsculas en
/// nombres de fichero, así que `Proyecto` y `proyecto` son la misma carpeta.
fn lowercase_component(component: Component) -> String {
    component.as_os_str().to_string_lossy().to_lowercase()
}

/// ¿Parece un secreto por su nombre? Recibe el nombre ya en minúsculas.
fn looks_sensitive(lowercase_name: &str) -> bool {
    SENSITIVE_NAME_PREFIXES
        .iter()
        .any(|prefix| lowercase_name.starts_with(prefix))
        || SENSITIVE_NAME_FRAGMENTS
            .iter()
            .any(|fragment| lowercase_name.contains(fragment))
}

/// ¿Es un nombre de fichero que el búho puede comentar? Mira nombre y extensión,
/// nunca el contenido. Recibe el nombre ya en minúsculas.
fn is_allowed_file_name(lowercase_name: &str) -> bool {
    if looks_sensitive(lowercase_name) {
        return false;
    }
    let extension = Path::new(lowercase_name)
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("");
    ALLOWED_EXTENSIONS.contains(&extension) && !SENSITIVE_EXTENSIONS.contains(&extension)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOT: &str = r"C:\proyecto";

    /// Comprueba una ruta dentro de `ROOT` que no es un enlace.
    fn is_allowed_in_root(path: &str) -> bool {
        is_path_allowed(Path::new(ROOT), Path::new(path), false)
    }

    #[test]
    fn acepta_fichero_admitido_dentro_de_la_raiz() {
        assert!(is_allowed_in_root(r"C:\proyecto\src\main.rs"));
    }

    #[test]
    fn rechaza_rutas_fuera_de_la_raiz() {
        assert!(!is_allowed_in_root(r"C:\otro\main.rs"));
    }

    #[test]
    fn rechaza_carpeta_hermana_que_empieza_igual_que_la_raiz() {
        assert!(!is_allowed_in_root(r"C:\proyecto-viejo\main.rs"));
    }

    #[test]
    fn rechaza_salir_de_la_raiz_con_componentes_parent() {
        assert!(!is_allowed_in_root(r"C:\proyecto\..\secreto\main.rs"));
    }

    #[test]
    fn rechaza_la_propia_raiz() {
        assert!(!is_allowed_in_root(ROOT));
    }

    #[test]
    fn acepta_raiz_escrita_con_otras_mayusculas() {
        let root = Path::new(r"C:\Proyecto");
        assert!(is_path_allowed(root, Path::new(r"c:\proyecto\a.rs"), false));
    }

    #[test]
    fn acepta_extension_en_mayusculas() {
        assert!(is_allowed_in_root(r"C:\proyecto\LEEME.MD"));
    }

    #[test]
    fn acepta_extensiones_de_lenguajes_habituales() {
        // Una muestra de cada familia: sistemas, scripting, web, funcional, marcado.
        let names = [
            "main.c",
            "util.cpp",
            "api.h",
            "App.java",
            "Program.cs",
            "main.go",
            "lib.rb",
            "index.php",
            "tool.py",
            "run.sh",
            "setup.ps1",
            "build.bat",
            "app.jsx",
            "view.tsx",
            "page.html",
            "style.scss",
            "Main.hs",
            "core.clj",
            "app.ex",
            "Model.kt",
            "Lib.scala",
            "page.vue",
            "schema.sql",
            "api.proto",
        ];
        for name in names {
            let path = format!(r"C:\proyecto\{name}");
            assert!(is_allowed_in_root(&path), "debería admitirse {name}");
        }
    }

    #[test]
    fn rechaza_datos_que_pueden_contener_informacion_del_usuario() {
        for name in ["datos.csv", "app.log", "copia.db", "notebook.ipynb"] {
            let path = format!(r"C:\proyecto\{name}");
            assert!(!is_allowed_in_root(&path), "debería rechazarse {name}");
        }
    }

    #[test]
    fn rechaza_extension_que_no_esta_en_la_lista() {
        assert!(!is_allowed_in_root(r"C:\proyecto\foto.png"));
    }

    #[test]
    fn rechaza_fichero_sin_extension() {
        assert!(!is_allowed_in_root(r"C:\proyecto\Makefile"));
    }

    #[test]
    fn rechaza_contenido_de_carpetas_excluidas() {
        for folder in EXCLUDED_FOLDERS {
            let path = format!(r"C:\proyecto\{folder}\x.rs");
            assert!(!is_allowed_in_root(&path), "debería excluirse {folder}");
        }
    }

    #[test]
    fn no_excluye_carpetas_que_solo_contienen_el_nombre_excluido() {
        assert!(is_allowed_in_root(r"C:\proyecto\mis_targets\a.rs"));
        assert!(is_allowed_in_root(r"C:\proyecto\builder\a.rs"));
    }

    #[test]
    fn rechaza_variantes_de_env() {
        for name in [".env", ".env.local", ".ENV.production"] {
            let path = format!(r"C:\proyecto\{name}");
            assert!(!is_allowed_in_root(&path), "debería rechazarse {name}");
        }
    }

    #[test]
    fn rechaza_claves_y_credenciales_por_nombre_o_extension() {
        let names = [
            "id_rsa.rs",
            "clave.pem",
            "server.KEY",
            "cert.pfx",
            "backup.p12",
            "vault.kdbx",
            "my_secret_notes.txt",
            "api_token.json",
            "credentials.json",
            "password_list.txt",
        ];
        for name in names {
            let path = format!(r"C:\proyecto\{name}");
            assert!(!is_allowed_in_root(&path), "debería rechazarse {name}");
        }
    }

    #[test]
    fn rechaza_tokenizer_como_falso_positivo_aceptado() {
        // Consecuencia conocida de la regla del fragmento `token` (§5.4).
        assert!(!is_allowed_in_root(r"C:\proyecto\tokenizer.rs"));
    }

    #[test]
    fn rechaza_enlaces_simbolicos_aunque_su_nombre_sea_valido() {
        let root = Path::new(ROOT);
        assert!(!is_path_allowed(
            root,
            Path::new(r"C:\proyecto\enlace.rs"),
            true
        ));
    }
}
