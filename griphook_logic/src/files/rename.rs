//! Contains the functions for renaming files

use std::collections::HashSet;
use std::path::PathBuf;
use std::{fmt, fs, io};

use regex::Regex;

use super::ImageFile;

/// Specifies an Operation which renames files matching a [`parser`](RenameOperation::parser)
/// regular expression as specified by a [`replacement`](RenameOperation::replacement)
/// string.
pub struct RenameOperation<'a> {
    /// The list of files to be renamed. They should all already match
    /// [`parser`](RenameOperation::parser).
    pub files: &'a [ImageFile],
    /// Determines how parts of the filenames are extracted as Regex capture groups.
    pub parser: &'a str,
    /// Specifies how the files should be renamed.
    ///
    /// Capture groups in `replacement` specified by `$xyz` or `$n` are expanded
    /// to the values captured by [`parser`](RenameOperation::parser).
    pub replacement: &'a str,
    /// The string to which the special variable `$name` should be expanded in
    /// [`replacement`](RenameOperation::replacement).
    pub set_name: &'a str,
}

impl<'a> RenameOperation<'a> {
    pub fn execute(&self) -> Result<Vec<(PathBuf, PathBuf)>, RenameError> {
        let filter = Regex::new(self.parser).map_err(RenameError::InvalidRegex)?;
        let mut renames = Vec::new();
        for file in self.files {
            if file.selected {
                let filename = file.path.file_name().ok_or(RenameError::FilenameNotAccessible(file.path.clone()))?;
                let filename = filename.to_str()
                    .ok_or_else(|| RenameError::NonUnicodeFileName(filename.to_owned()))?;
                let replacement = self.replacement.replace("$name", self.set_name);
                let filename_new = filter.replace(filename, replacement);
                renames.push((file.path.clone(), file.path.with_file_name(PathBuf::from(filename_new.as_ref()))));
            }
        }
        let renames = renames;

        // Diligence checks: Target names should be unique, no file should be
        // renamed to the current name of another file and no target file should already exist.
        let sources = renames.iter().map(|(from, _)| from).collect::<HashSet<_>>();
        let targets = renames.iter().map(|(_, to)| to).collect::<HashSet<_>>();
        if !targets.is_disjoint(&sources) {
            return Err(RenameError::TargetToSource);
        }
        if targets.len() != renames.len() {
            return Err(RenameError::DuplicateFileNames);
        }
        for (source, target) in &renames {
            if target.exists() {
                return Err(RenameError::TargetExists(target.to_owned()));
            }

            // Check for accompanying pp3-file
            let mut source_with_pp3 = source.to_owned();
            source_with_pp3.add_extension("pp3");
            let mut target_with_pp3 = target.to_owned();
            target_with_pp3.add_extension("pp3");
            // Only error, if the pp3-target exists and a source pp3-file exists,
            // that would be renamed to this target file.
            if target_with_pp3.exists() && source_with_pp3.exists() {
                return Err(RenameError::TargetExists(target_with_pp3.to_owned()));
            }
        }
        for (from, to) in &renames {
            fs::rename(from, to)
                .map_err(|err| RenameError::OnRename { from: from.clone(), to: to.clone(), err: err.to_string() })?;

            // Rename accompanying pp3-file
            let mut from_with_pp3 = from.to_owned();
            from_with_pp3.add_extension("pp3");
            let mut to_with_pp3 = to.to_owned();
            to_with_pp3.add_extension("pp3");
            match fs::rename(&from_with_pp3, &to_with_pp3) {
                Ok(_) => (),
                Err(err) if err.kind() == io::ErrorKind::NotFound => (),
                Err(err) => return Err(RenameError::OnRenamePP3 { from: from_with_pp3.clone(), to: to_with_pp3.clone(), err: err.to_string() }),
            }
        }

        Ok(renames)
    }
}

#[derive(Debug, Clone)]
pub enum RenameError {
    InvalidRegex(regex::Error),
    FilenameNotAccessible(PathBuf),
    NonUnicodeFileName(std::ffi::OsString),
    TargetToSource,
    DuplicateFileNames,
    TargetExists(PathBuf),
    TargetPP3Exists(PathBuf),
    OnRename{ from: PathBuf, to: PathBuf, err: String},
    OnRenamePP3{ from: PathBuf, to: PathBuf, err: String}
}

impl fmt::Display for RenameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use RenameError::*;
        match self {
            InvalidRegex(err) => write!(f, "Invalid regular expression: {}", err),
            FilenameNotAccessible(path) => write!(
                f, "Filename of path {} could not be obtained", path.to_string_lossy()
            ),
            NonUnicodeFileName(name) => write!(
                f, "File {} has a non-unicode filename", name.to_string_lossy()
            ),
            TargetToSource => write!(
                f, "Some files would be renamed to the original name of another file"
            ),
            DuplicateFileNames => write!(f, "Some files would be renamed to identical names"),
            TargetExists(path) => write!(
                f, "Target file {} already exists", path.to_string_lossy()
            ),
            TargetPP3Exists(path) => write!(
                f, "pp3 Target file {} already exists", path.to_string_lossy()
            ),
            OnRename{ from, to, err } => write!(
                f, "Error when renaming file {} into {}: {}",
                from.to_string_lossy(), to.to_string_lossy(), err
            ),
            OnRenamePP3{ from, to, err } => write!(
                f, "Error when renaming pp3 file {} into {}: {}",
                from.to_string_lossy(), to.to_string_lossy(), err
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{DEFAULT_PARSER, DEFAULT_REPLACEMENT};
    use super::*;

    #[test]
    #[ignore]
    // Ignored because it manipulates disc
    fn replacement_expands_captures_and_set_name() {
        let directory = std::env::temp_dir().join(format!("image-renamer-{}", std::process::id()));
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(&directory).unwrap();
        let source = directory.join("img_2024-01-02_03-04-05_ada_camera.ORF");
        fs::write(&source, []).unwrap();
        let files = [ImageFile {
            path: source.clone(),
            selected: true,
        }];
        let renamed = RenameOperation {
            files: &files,
            parser: DEFAULT_PARSER,
            replacement: DEFAULT_REPLACEMENT,
            set_name: "holiday"
        }
            .execute()
            .unwrap();
        assert_eq!(
            renamed[0].1.file_name().unwrap(),
            "img_2024-01-02_03-04-05_ada_camera_holiday.ORF"
        );
        assert!(renamed[0].1.exists());
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    #[ignore]
    // Ignored because it manipulates disc
    fn replacement_pp3() {
        let directory = std::env::temp_dir().join(format!("image-renamer-{}", std::process::id()));
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(&directory).unwrap();
        let source = directory.join("img_2024-01-02_03-04-05_ada_camera.ORF");
        fs::write(&source, []).unwrap();
        let source_pp3 = directory.join("img_2024-01-02_03-04-05_ada_camera.ORF.pp3");
        fs::write(&source_pp3, []).unwrap();
        let files = [ImageFile {
            path: source.clone(),
            selected: true,
        }];
        let renamed = RenameOperation {
            files: &files,
            parser: DEFAULT_PARSER,
            replacement: DEFAULT_REPLACEMENT,
            set_name: "holiday"
        }
            .execute()
            .unwrap();
        assert_eq!(
            renamed[0].1.file_name().unwrap(),
            "img_2024-01-02_03-04-05_ada_camera_holiday.ORF"
        );
        assert!(renamed[0].1.exists());
        assert!(directory.join("img_2024-01-02_03-04-05_ada_camera_holiday.ORF.pp3").exists());
        assert!(!directory.join("img_2024-01-02_03-04-05_ada_camera.ORF").exists());
        assert!(!directory.join("img_2024-01-02_03-04-05_ada_camera.ORF.pp3").exists());
        let _ = fs::remove_dir_all(directory);
    }
}