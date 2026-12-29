// SPDX-License-Identifier: AGPL-3.0-or-later
//! Table des modèles Niimbot et choix de la tâche d'impression (portage de `printer_models.ts` et de
//! `findPrintTask` de niimbluelib 0.50.0).

pub use super::models_table::PRINT_TASK_NAMES;
use super::models_table::{MODELS, MODEL_PRINT_TASKS};

/// Sens d'impression : `Left` = image tournée de 90° (D110), `Top` = image telle quelle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrintDirection {
    Left,
    Top,
}

/// Caractéristiques d'un modèle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModelMeta {
    pub model: &'static str,
    pub ids: &'static [u16],
    pub dpi: u16,
    pub print_direction: PrintDirection,
    pub paper_types: &'static [u8],
    pub density_min: u8,
    pub density_max: u8,
    pub density_default: u8,
}

/// Tous les modèles connus (table de niimbluelib), pour filtrer les imprimantes trouvées par nom.
pub fn all_models() -> &'static [ModelMeta] {
    MODELS
}

/// Modèle d'après l'identifiant renvoyé par l'imprimante (`getPrinterMetaById`).
pub fn model_by_id(id: u16) -> Option<&'static ModelMeta> {
    MODELS.iter().find(|m| m.ids.contains(&id))
}

/// Modèle d'après son nom (`getPrinterMetaByModel`).
pub fn model_by_name(name: &str) -> Option<&'static ModelMeta> {
    MODELS.iter().find(|m| m.model == name)
}

/// Tâche d'impression d'un modèle (`findPrintTask`) : correspondance exacte modèle + version de protocole, puis
/// modèle seul, sinon « D110M_V4 » pour un protocole ≥ 4.
pub fn find_print_task(model: &str, protocol_version: Option<u8>) -> Option<&'static str> {
    let tasks: Vec<&'static str> = {
        let mut t: Vec<&'static str> = Vec::new();
        for (task, _, _) in MODEL_PRINT_TASKS {
            if !t.contains(task) {
                t.push(task);
            }
        }
        t
    };
    let exact = tasks.iter().find(|task| {
        MODEL_PRINT_TASKS.iter().any(|(t, m, v)| t == *task && *m == model && v.is_some() && *v == protocol_version)
    });
    let found = exact.or_else(|| tasks.iter().find(|task| MODEL_PRINT_TASKS.iter().any(|(t, m, v)| t == *task && *m == model && v.is_none())));
    match found {
        Some(t) => Some(t),
        None if protocol_version.is_some_and(|v| v >= 4) => Some("D110M_V4"),
        None => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn d110() {
        let m = model_by_id(2304).unwrap();
        assert_eq!((m.model, m.print_direction, m.density_min, m.density_max, m.density_default), ("D110", PrintDirection::Left, 1, 3, 2));
        assert_eq!(find_print_task("D110", Some(3)), Some("D110"));
        assert_eq!(find_print_task("D11", Some(2)), Some("D110"));
        assert_eq!(find_print_task("D110_M", Some(4)), Some("D110M_V4"));
        assert_eq!(find_print_task("D110_M", None), Some("B1"));
        assert_eq!(find_print_task("INCONNU", Some(5)), Some("D110M_V4"));
        assert!(PRINT_TASK_NAMES.contains(&"D110"));
    }
}
