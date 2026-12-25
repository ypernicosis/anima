// Port of KiCad 10.0.8 common/jobs/jobset.cpp, jobs_output_folder.cpp and jobs_output_archive.cpp (the file format).

use std::fmt;

use serde_json::{Map, Value};

use crate::jobs::params::{JobBase, JobError, Param, read};
use crate::jobs::{Job, UnknownJob};
use crate::json_enum;
use crate::kiid::Kiid;
use crate::project::json;

pub const JOBSET_SCHEMA_VERSION: i64 = 1;

json_enum! {
    pub enum DestinationType { Folder = "folder", Archive = "archive" }
}

#[derive(Debug, Clone, PartialEq)]
pub struct JobsetJob {
    pub id: String,
    pub job_type: String,
    pub description: String,
    pub job: Job,
}

#[derive(Debug, Clone, PartialEq)]
pub struct JobsetDestination {
    pub id: String,
    pub destination_type: DestinationType,
    pub description: String,
    pub only: Vec<String>,
    pub output_path: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Jobset {
    pub jobs: Vec<JobsetJob>,
    pub destinations: Vec<JobsetDestination>,
    original: Map<String, Value>,
}

#[derive(Debug)]
pub enum JobsetError {
    Json(json::JsonError),
    NotAnObject,
    Missing { entry: &'static str, key: &'static str },
    Job(JobError),
}

impl fmt::Display for JobsetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            JobsetError::Json(error) => error.fmt(f),
            JobsetError::NotAnObject => write!(f, "a jobset file holds a JSON object"),
            JobsetError::Missing { entry, key } => write!(f, "a jobset {entry} has no \"{key}\""),
            JobsetError::Job(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for JobsetError {}

fn required_string(entry: &Value, key: &'static str, kind: &'static str) -> Result<String, JobsetError> {
    entry
        .get(key)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or(JobsetError::Missing { entry: kind, key })
}

impl JobsetJob {
    fn from_json(entry: &Value) -> Result<JobsetJob, JobsetError> {
        let job_type = required_string(entry, "type", "job")?;
        let id = required_string(entry, "id", "job")?;
        let description = read(entry, "description", String::new()).map_err(JobsetError::Job)?;
        let settings = entry.get("settings").ok_or(JobsetError::Missing { entry: "job", key: "settings" })?;
        let job = match Job::create(&job_type) {
            Some(mut job) => {
                job.read_params(settings).map_err(JobsetError::Job)?;
                job
            }
            None => Job::Unknown(UnknownJob {
                base: JobBase::new(false),
                job_type: job_type.clone(),
                settings: settings.clone(),
            }),
        };
        Ok(JobsetJob { id, job_type, description, job })
    }

    fn to_json(&self) -> Value {
        let mut entry = Map::new();
        entry.insert("id".into(), self.id.to_json());
        entry.insert("type".into(), self.job_type.to_json());
        entry.insert("description".into(), self.description.to_json());
        entry.insert("settings".into(), self.job.to_settings());
        Value::Object(entry)
    }
}

impl JobsetDestination {
    fn from_json(entry: &Value) -> Result<JobsetDestination, JobsetError> {
        let id = match entry.get("id") {
            Some(_) => required_string(entry, "id", "output")?,
            None => Kiid::random().to_string(),
        };
        let destination_type = entry.get("type").ok_or(JobsetError::Missing { entry: "output", key: "type" })?;
        let destination_type = DestinationType::from_json(destination_type).expect("enumerations always read");
        let only = read(entry, "only", Vec::<String>::new()).map_err(JobsetError::Job)?;
        let description = read(entry, "description", String::new()).map_err(JobsetError::Job)?;
        let settings = entry.get("settings").ok_or(JobsetError::Missing { entry: "output", key: "settings" })?;
        let output_path = read(settings, "output_path", String::new()).map_err(JobsetError::Job)?;
        Ok(JobsetDestination { id, destination_type, description, only, output_path })
    }

    fn to_json(&self) -> Value {
        let mut settings = Map::new();
        settings.insert("output_path".into(), self.output_path.to_json());
        if self.destination_type == DestinationType::Archive {
            settings.insert("format".into(), "zip".to_string().to_json());
        }
        let mut entry = Map::new();
        entry.insert("id".into(), self.id.to_json());
        entry.insert("type".into(), self.destination_type.to_json());
        entry.insert("only".into(), self.only.to_json());
        entry.insert("description".into(), self.description.to_json());
        entry.insert("settings".into(), Value::Object(settings));
        Value::Object(entry)
    }
}

impl Jobset {
    pub fn new(jobs: Vec<JobsetJob>, destinations: Vec<JobsetDestination>) -> Jobset {
        Jobset { jobs, destinations, original: Map::new() }
    }

    pub fn parse(text: &str) -> Result<Jobset, JobsetError> {
        let Value::Object(original) = json::parse(text).map_err(JobsetError::Json)? else {
            return Err(JobsetError::NotAnObject);
        };
        let entries = |key: &str| match original.get(key) {
            Some(Value::Array(entries)) => entries.clone(),
            _ => Vec::new(),
        };
        let jobs = entries("jobs").iter().map(JobsetJob::from_json).collect::<Result<_, _>>()?;
        let destinations = entries("outputs").iter().map(JobsetDestination::from_json).collect::<Result<_, _>>()?;
        Ok(Jobset { jobs, destinations, original })
    }

    pub fn to_text(&self) -> String {
        let mut file = self.original.clone();
        file.insert("jobs".into(), Value::Array(self.jobs.iter().map(JobsetJob::to_json).collect()));
        file.insert("outputs".into(), Value::Array(self.destinations.iter().map(JobsetDestination::to_json).collect()));
        let mut meta = match file.remove("meta") {
            Some(Value::Object(meta)) => meta,
            _ => Map::new(),
        };
        meta.insert("version".into(), Value::from(JOBSET_SCHEMA_VERSION));
        file.insert("meta".into(), Value::Object(meta));
        json::dump(&Value::Object(file))
    }

    pub fn find_destination(&self, text: &str) -> Option<&JobsetDestination> {
        let mut matching = self.destinations.iter().filter(|d| d.id == text || d.description == text);
        let found = matching.next()?;
        matching.next().is_none().then_some(found)
    }

    pub fn jobs_for_destination(&self, destination: &JobsetDestination) -> Vec<&JobsetJob> {
        if destination.only.is_empty() {
            return self.jobs.iter().collect();
        }
        destination.only.iter().filter_map(|id| self.jobs.iter().find(|job| &job.id == id)).collect()
    }
}
