// Port of KiCad 10.0.8 gerbview/job_file_reader.cpp (GERBER_JOBFILE_READER::ReadGerberJobFile).

#[derive(Debug, PartialEq, Eq)]
pub enum JobFile<T = String> {
    Files(Vec<T>),
    Outdated,
    Unreadable,
}

pub const OUTDATED_JOB_FILE: &str = "This job file uses an outdated format. Please recreate it.";

pub fn read_job_file(text: &str) -> JobFile {
    read_job_entries(text, |path, _| path.to_owned())
}

pub fn read_job_entries<T>(text: &str, file: impl Fn(&str, Option<&str>) -> T) -> JobFile<T> {
    let Some(first) = text.lines().next() else { return JobFile::Unreadable };
    if !first.contains('{') {
        return JobFile::Outdated;
    }
    let Ok(json) = serde_json::from_str::<serde_json::Value>(text) else { return JobFile::Unreadable };
    let Some(entries) = json["FilesAttributes"].as_array() else { return JobFile::Files(Vec::new()) };
    let paths: Option<Vec<T>> = entries.iter().map(|entry| entry["Path"].as_str().map(|path| file(path, entry["FileFunction"].as_str()))).collect();
    paths.map_or(JobFile::Unreadable, JobFile::Files)
}
