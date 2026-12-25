// Port of KiCad 10.0.8 common/import_gfx/graphics_import_mgr.cpp (GetPlugin and GetPluginByExt), with the names and the file extensions of
// common/import_gfx/dxf_import_plugin.h and common/import_gfx/svg_import_plugin.h.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GfxFileT {
    Dxf,
    Svg,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportPlugin {
    pub file_type: GfxFileT,
    pub name: &'static str,
    pub file_extensions: &'static [&'static str],
}

pub fn importable_file_types() -> [GfxFileT; 2] {
    [GfxFileT::Dxf, GfxFileT::Svg]
}

pub fn get_plugin(file_type: GfxFileT) -> ImportPlugin {
    match file_type {
        GfxFileT::Dxf => ImportPlugin { file_type, name: "AutoCAD DXF", file_extensions: &["dxf"] },
        GfxFileT::Svg => ImportPlugin { file_type, name: "Scalable Vector Graphics", file_extensions: &["svg"] },
    }
}

pub fn get_plugin_by_ext(extension: &str) -> Option<ImportPlugin> {
    importable_file_types().into_iter().map(get_plugin).find(|plugin| plugin.file_extensions.iter().any(|candidate| candidate.eq_ignore_ascii_case(extension)))
}
