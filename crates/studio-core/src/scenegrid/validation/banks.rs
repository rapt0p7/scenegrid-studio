//! Bank membership, identity, and cross-bank composite warning validators.

use std::collections::{BTreeMap, BTreeSet};

use crate::scenegrid::model::{BankConfig, ContainerSourceItem, SoundKind, StudioProject};

use super::{DiagnosticCode, EntityType, ValidationReport};

struct CrossBankCheck<'a> {
    sound_id: &'a str,
    kind_label: &'a str,
    field_path: &'a str,
    code: DiagnosticCode,
}

pub(super) fn validate_banks(project: &StudioProject, report: &mut ValidationReport) {
    if project.banks.is_empty() {
        report.push_error(
            DiagnosticCode::NoBanksDefined,
            EntityType::Project,
            "project",
            "banks",
            "No banks defined in project. At least one bank is required.",
        );
        return;
    }

    let mut sound_to_banks = BTreeMap::<&str, Vec<&str>>::new();
    for (bank_id, bank) in &project.banks {
        validate_bank_entry(project, bank_id, bank, &mut sound_to_banks, report);
    }

    validate_sound_bank_membership(project, &sound_to_banks, report);
}

fn validate_bank_entry<'a>(
    project: &'a StudioProject,
    bank_id: &'a str,
    bank: &'a BankConfig,
    sound_to_banks: &mut BTreeMap<&'a str, Vec<&'a str>>,
    report: &mut ValidationReport,
) {
    if bank_id.is_empty() {
        report.push_error(
            DiagnosticCode::EmptyIdentifier,
            EntityType::Bank,
            bank_id,
            "banks",
            "Bank identifier must not be empty.",
        );
    }

    if let Some(ref declared_id) = bank.id {
        validate_bank_declared_id(project, bank_id, declared_id, report);
    }

    if bank.sounds.is_empty() {
        report.push_error(
            DiagnosticCode::EmptyBank,
            EntityType::Bank,
            bank_id,
            format!("banks.{bank_id}.sounds"),
            format!("Bank '{bank_id}' must contain at least one sound."),
        );
    }

    let mut seen_in_bank = BTreeSet::<&str>::new();
    for (idx, sound_ref) in bank.sounds.iter().enumerate() {
        let field_path = format!("banks.{bank_id}.sounds[{idx}]");
        if !seen_in_bank.insert(sound_ref.as_str()) {
            report.push_error(
                DiagnosticCode::DuplicateSoundInBank,
                EntityType::Bank,
                bank_id,
                &field_path,
                format!("Bank '{bank_id}' lists sound '{sound_ref}' more than once."),
            );
        } else {
            sound_to_banks
                .entry(sound_ref.as_str())
                .or_default()
                .push(bank_id);
        }

        if !project.sounds.contains_key(sound_ref) {
            report.push_error(
                DiagnosticCode::UnknownSoundReference,
                EntityType::Bank,
                bank_id,
                &field_path,
                format!("Bank '{bank_id}' references unknown sound '{sound_ref}'."),
            );
        }
    }
}

fn validate_bank_declared_id(
    project: &StudioProject,
    bank_id: &str,
    declared_id: &str,
    report: &mut ValidationReport,
) {
    if declared_id.is_empty() {
        report.push_error(
            DiagnosticCode::EmptyIdentifier,
            EntityType::Bank,
            bank_id,
            format!("banks.{bank_id}.id"),
            format!("Bank '{bank_id}' specifies an empty optional id."),
        );
    } else if declared_id != bank_id {
        if !project.banks.contains_key(declared_id) {
            report.push_error(
                DiagnosticCode::UnknownBankReference,
                EntityType::Bank,
                bank_id,
                format!("banks.{bank_id}.id"),
                format!(
                    "Bank '{bank_id}' declares optional id '{declared_id}', which does not match any known bank."
                ),
            );
        } else {
            report.push_error(
                DiagnosticCode::BankIdMismatch,
                EntityType::Bank,
                bank_id,
                format!("banks.{bank_id}.id"),
                format!(
                    "Bank '{bank_id}' declares optional id '{declared_id}' that mismatches map key '{bank_id}'."
                ),
            );
        }
    }
}

fn validate_sound_bank_membership(
    project: &StudioProject,
    sound_to_banks: &BTreeMap<&str, Vec<&str>>,
    report: &mut ValidationReport,
) {
    for (sound_id, bank_list) in sound_to_banks {
        if bank_list.len() > 1 {
            report.push_error(
                DiagnosticCode::SoundInMultipleBanks,
                EntityType::Sound,
                *sound_id,
                "banks",
                format!(
                    "Sound '{sound_id}' belongs to multiple banks [{}]; SceneGrid requires exactly one bank per bank-assigned sound.",
                    bank_list.join(", ")
                ),
            );
        }
    }

    for (sound_id, sound) in &project.sounds {
        if matches!(
            sound.kind,
            SoundKind::Leaf | SoundKind::Layered | SoundKind::SmartLoop
        ) && !sound_to_banks.contains_key(sound_id.as_str())
        {
            report.push_error(
                DiagnosticCode::SoundMissingFromBanks,
                EntityType::Sound,
                sound_id,
                "banks",
                format!(
                    "Sound '{sound_id}' ({:?}) is not assigned to any bank and cannot be loaded.",
                    sound.kind
                ),
            );
        }

        if sound.kind == SoundKind::Container
            && let Some(ref container) = sound.container
        {
            check_cross_bank_sources(
                &CrossBankCheck {
                    sound_id,
                    kind_label: "Container",
                    field_path: &format!("sounds.{sound_id}.container.sources"),
                    code: DiagnosticCode::ContainerCrossBankChildren,
                },
                &container.sources,
                sound_to_banks,
                report,
            );
        }

        if sound.kind == SoundKind::Scatterer
            && let Some(ref scatterer) = sound.scatterer
        {
            check_cross_bank_sources(
                &CrossBankCheck {
                    sound_id,
                    kind_label: "Scatterer",
                    field_path: &format!("sounds.{sound_id}.scatterer.sources"),
                    code: DiagnosticCode::ScattererCrossBankChildren,
                },
                &scatterer.sources,
                sound_to_banks,
                report,
            );
        }
    }
}

fn check_cross_bank_sources(
    check: &CrossBankCheck<'_>,
    sources: &[ContainerSourceItem],
    sound_to_banks: &BTreeMap<&str, Vec<&str>>,
    report: &mut ValidationReport,
) {
    let mut distinct_banks = BTreeSet::<&str>::new();
    for item in sources {
        if let Some(banks) = sound_to_banks.get(item.sound_id()) {
            for bank_id in banks {
                distinct_banks.insert(*bank_id);
            }
        }
    }
    if distinct_banks.len() > 1 {
        let bank_names: Vec<&str> = distinct_banks.into_iter().collect();
        report.push_warning(
            check.code,
            EntityType::Sound,
            check.sound_id,
            check.field_path,
            format!(
                "{} '{}' uses sounds from different banks [{}]; ensure they are loaded together to avoid missing sounds.",
                check.kind_label,
                check.sound_id,
                bank_names.join(", ")
            ),
        );
    }
}
