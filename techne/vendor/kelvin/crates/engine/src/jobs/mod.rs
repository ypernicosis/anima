// Port of KiCad 10.0.8 common/jobs/job_registry.* and the job classes under common/jobs/.

pub(crate) mod bom_model;
pub(crate) mod bom_strings;
mod descriptions;
pub mod destinations;
pub mod jobset;
pub mod layers;
pub mod other;
mod output_path;
pub use output_path::{expand_env_substitutions, expand_path_variables, project_path_variables, resolve_uri_by_env_vars};
pub mod params;
pub mod pcb;
pub mod project_files;
pub mod sch_bom;
pub mod upgrade;

use serde_json::{Map, Value};

pub use other::*;
pub use params::{JobBase, JobChoices, JobError, LayerRef, MillimetresInFile, Param};
pub use pcb::*;

#[derive(Debug, Clone, PartialEq)]
pub struct UnknownJob {
    pub base: JobBase,
    pub job_type: String,
    pub settings: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Job {
    PcbDrc(PcbDrc),
    SchErc(SchErc),
    PcbRender(PcbRender),
    PcbImport(PcbImport),
    PcbUpgrade(PcbUpgrade),
    SchUpgrade(SchUpgrade),
    FpUpgrade(FpUpgrade),
    SymUpgrade(SymUpgrade),
    FpExportSvg(FpExportSvg),
    SymExportSvg(SymExportSvg),
    ExportPcbGerbers(ExportPcbGerbers),
    ExportPcbDrill(ExportPcbDrill),
    ExportPcbDxf(ExportPcbDxf),
    ExportPcbPdf(ExportPcbPdf),
    ExportPcbPs(ExportPcbPs),
    ExportPcbSvg(ExportPcbSvg),
    ExportPcbHpgl(ExportPcbHpgl),
    ExportPcb3d(ExportPcb3d),
    ExportPcbGencad(ExportPcbGencad),
    ExportPcbIpc2581(ExportPcbIpc2581),
    ExportPcbIpcd356(ExportPcbIpcd356),
    ExportPcbOdb(ExportPcbOdb),
    ExportPcbPos(ExportPcbPos),
    ExportPcbStats(ExportPcbStats),
    ExportSchPlot(ExportSchPlot),
    ExportSchBom(ExportSchBom),
    ExportSchNetlist(ExportSchNetlist),
    ExportSchPythonBom(ExportSchPythonBom),
    SpecialCopyFiles(SpecialCopyFiles),
    SpecialExecute(SpecialExecute),
    JobsetRun(JobsetRun),
    Unknown(UnknownJob),
}

macro_rules! each_job {
    ($job:expr, $bound:ident => $body:expr) => {
        match $job {
            Job::PcbDrc($bound) => $body,
            Job::SchErc($bound) => $body,
            Job::PcbRender($bound) => $body,
            Job::PcbImport($bound) => $body,
            Job::PcbUpgrade($bound) => $body,
            Job::SchUpgrade($bound) => $body,
            Job::FpUpgrade($bound) => $body,
            Job::SymUpgrade($bound) => $body,
            Job::FpExportSvg($bound) => $body,
            Job::SymExportSvg($bound) => $body,
            Job::ExportPcbGerbers($bound) => $body,
            Job::ExportPcbDrill($bound) => $body,
            Job::ExportPcbDxf($bound) => $body,
            Job::ExportPcbPdf($bound) => $body,
            Job::ExportPcbPs($bound) => $body,
            Job::ExportPcbSvg($bound) => $body,
            Job::ExportPcbHpgl($bound) => $body,
            Job::ExportPcb3d($bound) => $body,
            Job::ExportPcbGencad($bound) => $body,
            Job::ExportPcbIpc2581($bound) => $body,
            Job::ExportPcbIpcd356($bound) => $body,
            Job::ExportPcbOdb($bound) => $body,
            Job::ExportPcbPos($bound) => $body,
            Job::ExportPcbStats($bound) => $body,
            Job::ExportSchPlot($bound) => $body,
            Job::ExportSchBom($bound) => $body,
            Job::ExportSchNetlist($bound) => $body,
            Job::ExportSchPythonBom($bound) => $body,
            Job::SpecialCopyFiles($bound) => $body,
            Job::SpecialExecute($bound) => $body,
            Job::JobsetRun($bound) => $body,
            Job::Unknown($bound) => $body,
        }
    };
}

pub const REGISTERED_TYPES: [&str; 26] = [
    "pcb_drc",
    "sch_erc",
    "pcb_render",
    "pcb_export_gerbers",
    "pcb_export_drill",
    "pcb_export_dxf",
    "pcb_export_pdf",
    "pcb_export_ps",
    "pcb_export_svg",
    "pcb_export_hpgl",
    "pcb_export_3d",
    "pcb_export_gencad",
    "pcb_export_ipc2581",
    "pcb_export_ipcd356",
    "pcb_export_odb",
    "pcb_export_pos",
    "pcb_export_stats",
    "sch_export_plot_pdf",
    "sch_export_plot_dxf",
    "sch_export_plot_svg",
    "sch_export_plot_ps",
    "sch_export_plot_hpgl",
    "sch_export_bom",
    "sch_export_netlist",
    "special_copyfiles",
    "special_execute",
];

impl Job {
    pub fn create(job_type: &str) -> Option<Job> {
        Some(match job_type {
            "pcb_drc" => Job::PcbDrc(PcbDrc::default()),
            "sch_erc" => Job::SchErc(SchErc::default()),
            "pcb_render" => Job::PcbRender(PcbRender::default()),
            "pcb_export_gerbers" => Job::ExportPcbGerbers(ExportPcbGerbers::default()),
            "pcb_export_drill" => Job::ExportPcbDrill(ExportPcbDrill::default()),
            "pcb_export_dxf" => Job::ExportPcbDxf(ExportPcbDxf::default()),
            "pcb_export_pdf" => Job::ExportPcbPdf(ExportPcbPdf::default()),
            "pcb_export_ps" => Job::ExportPcbPs(ExportPcbPs::default()),
            "pcb_export_svg" => Job::ExportPcbSvg(ExportPcbSvg::default()),
            "pcb_export_hpgl" => Job::ExportPcbHpgl(ExportPcbHpgl::default()),
            "pcb_export_3d" => Job::ExportPcb3d(ExportPcb3d::default()),
            "pcb_export_gencad" => Job::ExportPcbGencad(ExportPcbGencad::default()),
            "pcb_export_ipc2581" => Job::ExportPcbIpc2581(ExportPcbIpc2581::default()),
            "pcb_export_ipcd356" => Job::ExportPcbIpcd356(ExportPcbIpcd356::default()),
            "pcb_export_odb" => Job::ExportPcbOdb(ExportPcbOdb::default()),
            "pcb_export_pos" => Job::ExportPcbPos(ExportPcbPos::default()),
            "pcb_export_stats" => Job::ExportPcbStats(ExportPcbStats::default()),
            "sch_export_plot_pdf" => Job::ExportSchPlot(ExportSchPlot::new(SchPlotFormat::Pdf)),
            "sch_export_plot_dxf" => Job::ExportSchPlot(ExportSchPlot::new(SchPlotFormat::Dxf)),
            "sch_export_plot_svg" => Job::ExportSchPlot(ExportSchPlot::new(SchPlotFormat::Svg)),
            "sch_export_plot_ps" => Job::ExportSchPlot(ExportSchPlot::new(SchPlotFormat::Post)),
            "sch_export_plot_hpgl" => Job::ExportSchPlot(ExportSchPlot::new(SchPlotFormat::Hpgl)),
            "sch_export_bom" => Job::ExportSchBom(ExportSchBom::default()),
            "sch_export_netlist" => Job::ExportSchNetlist(ExportSchNetlist::default()),
            "special_copyfiles" => Job::SpecialCopyFiles(SpecialCopyFiles::default()),
            "special_execute" => Job::SpecialExecute(SpecialExecute::default()),
            _ => return None,
        })
    }

    pub fn base(&self) -> Option<&JobBase> {
        match self {
            Job::JobsetRun(_) => None,
            Job::Unknown(job) => Some(&job.base),
            other => each_base(other),
        }
    }

    pub fn base_mut(&mut self) -> Option<&mut JobBase> {
        match self {
            Job::JobsetRun(_) => None,
            Job::Unknown(job) => Some(&mut job.base),
            other => each_base_mut(other),
        }
    }

    pub fn read_params(&mut self, settings: &Value) -> Result<(), JobError> {
        match self {
            Job::JobsetRun(_) => Ok(()),
            Job::Unknown(job) => {
                job.settings = settings.clone();
                Ok(())
            }
            Job::ExportSchPlot(job) => job.read_params(settings),
            Job::PcbDrc(job) => job.read_params(settings),
            Job::SchErc(job) => job.read_params(settings),
            Job::PcbRender(job) => job.read_params(settings),
            Job::PcbImport(job) => job.read_params(settings),
            Job::PcbUpgrade(job) => job.read_params(settings),
            Job::SchUpgrade(job) => job.read_params(settings),
            Job::FpUpgrade(job) => job.read_params(settings),
            Job::SymUpgrade(job) => job.read_params(settings),
            Job::FpExportSvg(job) => job.read_params(settings),
            Job::SymExportSvg(job) => job.read_params(settings),
            Job::ExportPcbGerbers(job) => job.read_params(settings),
            Job::ExportPcbDrill(job) => job.read_params(settings),
            Job::ExportPcbDxf(job) => job.read_params(settings),
            Job::ExportPcbPdf(job) => job.read_params(settings),
            Job::ExportPcbPs(job) => job.read_params(settings),
            Job::ExportPcbSvg(job) => job.read_params(settings),
            Job::ExportPcbHpgl(job) => job.read_params(settings),
            Job::ExportPcb3d(job) => job.read_params(settings),
            Job::ExportPcbGencad(job) => job.read_params(settings),
            Job::ExportPcbIpc2581(job) => job.read_params(settings),
            Job::ExportPcbIpcd356(job) => job.read_params(settings),
            Job::ExportPcbOdb(job) => job.read_params(settings),
            Job::ExportPcbPos(job) => job.read_params(settings),
            Job::ExportPcbStats(job) => job.read_params(settings),
            Job::ExportSchBom(job) => job.read_params(settings),
            Job::ExportSchNetlist(job) => job.read_params(settings),
            Job::ExportSchPythonBom(job) => job.read_params(settings),
            Job::SpecialCopyFiles(job) => job.read_params(settings),
            Job::SpecialExecute(job) => job.read_params(settings),
        }
    }

    pub fn option_choices(&self, key: &str) -> Option<Vec<Value>> {
        each_job!(self, inner => inner.option_choices(key))
    }

    pub fn to_settings(&self) -> Value {
        let mut settings = Map::new();
        match self {
            Job::JobsetRun(_) => {}
            Job::Unknown(job) => return job.settings.clone(),
            Job::ExportSchPlot(job) => job.write_params(&mut settings),
            Job::PcbDrc(job) => job.write_params(&mut settings),
            Job::SchErc(job) => job.write_params(&mut settings),
            Job::PcbRender(job) => job.write_params(&mut settings),
            Job::PcbImport(job) => job.write_params(&mut settings),
            Job::PcbUpgrade(job) => job.write_params(&mut settings),
            Job::SchUpgrade(job) => job.write_params(&mut settings),
            Job::FpUpgrade(job) => job.write_params(&mut settings),
            Job::SymUpgrade(job) => job.write_params(&mut settings),
            Job::FpExportSvg(job) => job.write_params(&mut settings),
            Job::SymExportSvg(job) => job.write_params(&mut settings),
            Job::ExportPcbGerbers(job) => job.write_params(&mut settings),
            Job::ExportPcbDrill(job) => job.write_params(&mut settings),
            Job::ExportPcbDxf(job) => job.write_params(&mut settings),
            Job::ExportPcbPdf(job) => job.write_params(&mut settings),
            Job::ExportPcbPs(job) => job.write_params(&mut settings),
            Job::ExportPcbSvg(job) => job.write_params(&mut settings),
            Job::ExportPcbHpgl(job) => job.write_params(&mut settings),
            Job::ExportPcb3d(job) => job.write_params(&mut settings),
            Job::ExportPcbGencad(job) => job.write_params(&mut settings),
            Job::ExportPcbIpc2581(job) => job.write_params(&mut settings),
            Job::ExportPcbIpcd356(job) => job.write_params(&mut settings),
            Job::ExportPcbOdb(job) => job.write_params(&mut settings),
            Job::ExportPcbPos(job) => job.write_params(&mut settings),
            Job::ExportPcbStats(job) => job.write_params(&mut settings),
            Job::ExportSchBom(job) => job.write_params(&mut settings),
            Job::ExportSchNetlist(job) => job.write_params(&mut settings),
            Job::ExportSchPythonBom(job) => job.write_params(&mut settings),
            Job::SpecialCopyFiles(job) => job.write_params(&mut settings),
            Job::SpecialExecute(job) => job.write_params(&mut settings),
        }
        Value::Object(settings)
    }
}

impl JobChoices for JobsetRun {
    fn option_choices(&self, _key: &str) -> Option<Vec<Value>> {
        None
    }
}

impl JobChoices for UnknownJob {
    fn option_choices(&self, _key: &str) -> Option<Vec<Value>> {
        None
    }
}

fn each_base(job: &Job) -> Option<&JobBase> {
    each_job!(job, inner => base_of(inner))
}

fn each_base_mut(job: &mut Job) -> Option<&mut JobBase> {
    each_job!(job, inner => base_of_mut(inner))
}

trait HasBase {
    fn base_ref(&self) -> Option<&JobBase>;
    fn base_mut_ref(&mut self) -> Option<&mut JobBase>;
}

macro_rules! has_base {
    ($($ty:ty),* $(,)?) => {$(
        impl HasBase for $ty {
            fn base_ref(&self) -> Option<&JobBase> { Some(&self.base) }
            fn base_mut_ref(&mut self) -> Option<&mut JobBase> { Some(&mut self.base) }
        }
    )*};
}

has_base!(
    PcbDrc, SchErc, PcbRender, PcbImport, PcbUpgrade, SchUpgrade, FpUpgrade, SymUpgrade, FpExportSvg, SymExportSvg,
    ExportPcbGerbers, ExportPcbDrill, ExportPcbDxf, ExportPcbPdf, ExportPcbPs, ExportPcbSvg, ExportPcbHpgl, ExportPcb3d,
    ExportPcbGencad, ExportPcbIpc2581, ExportPcbIpcd356, ExportPcbOdb, ExportPcbPos, ExportPcbStats, ExportSchPlot,
    ExportSchBom, ExportSchNetlist, ExportSchPythonBom, SpecialCopyFiles, SpecialExecute,
);

impl HasBase for JobsetRun {
    fn base_ref(&self) -> Option<&JobBase> {
        None
    }
    fn base_mut_ref(&mut self) -> Option<&mut JobBase> {
        None
    }
}

impl HasBase for UnknownJob {
    fn base_ref(&self) -> Option<&JobBase> {
        Some(&self.base)
    }
    fn base_mut_ref(&mut self) -> Option<&mut JobBase> {
        Some(&mut self.base)
    }
}

fn base_of<T: HasBase>(job: &T) -> Option<&JobBase> {
    job.base_ref()
}

fn base_of_mut<T: HasBase>(job: &mut T) -> Option<&mut JobBase> {
    job.base_mut_ref()
}
