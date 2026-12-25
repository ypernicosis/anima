from . import plugins as _plugins
from ._constants import *
from ._geometry import *
from ._items import *
from ._functions import *
from ._layer_ids import *
from ._casts import *
from ._lset import LSEQ, LSET
from ._netclass import NET_SETTINGS, NETCLASS
from ._zone_fill import ZONE_FILLER
from ._zone_settings import ZONE_SETTINGS
from ._seg import OPT_VECTOR2I, SEG
from ._vector3 import VECTOR3D
from ._units import *
from ._vector import FOOTPRINTS, GENERATORS, GROUPS, KIID_PATH, KIID_VECT_LIST, LSEQ, MARKERS, PADS_VEC, PCB_FIELD_VEC, PCB_FIELDS, PCB_POINTS, TRACKS_VEC, VECTOR_FP_3DMODEL, VECTOR_SHAPEPTR, VECTOR_VECTOR2I, VIA_DIMENSION_Vector, ZONES, base_seqVect, intVector, wxPoint_Vector
from ._paths import ExpandEnvVarSubstitutions, ExpandPathVariables, ExpandTextVars, GetGeneratedFieldDisplayName, ResolveProjectPath
from ._shape import SHAPE_CIRCLE, SHAPE_RECT, SHAPE_SEGMENT, SHAPE, SHAPE_COMPOUND, SHAPE_LINE_CHAIN, SHAPE_POLY_SET, SHAPE_ARC, SHAPE_LINE_CHAIN_BASE, SHAPE_SIMPLE
from ._shape_base import SHAPE_BASE
from ._shape_arc import SHAPE_ARC
from ._maps import MAP_STRING_STRING, NETCODES_MAP, NETNAMES_MAP, STRINGSET, netclasses_map, wxString
from ._data_structs import ARC_MID, CLIPPER_Z_VALUE, D356_RECORD, EDA_SHAPE_HATCH_CACHE_DATA, FOOTPRINT_COURTYARD_CACHE_DATA, FP_UNIT_INFO, ISOLATED_ISLANDS, JOBFILE_PARAMS, LAYERS_CHECKED, RN_DYNAMIC_LINE, ZONE_LAYER_PROPERTIES
from ._step_model import UTILS_STEP_MODEL
from ._structs import DRILL_PRECISION, DRILL_SPAN, DRILL_TOOL, FP_3DMODEL, LAYER, TEMPLATE_FIELDNAME, TEXT_ITEM_INFO, UTILS_BOX3D
from ._string import str_utf8_Map, string
from ._swig import SwigPyIterator
from ._utf8 import UTF8
from ._variant import FOOTPRINT_VARIANT
from ._formatter import FILE_OUTPUTFORMATTER, IO_ERROR, KI_PARAM_ERROR, OUTPUTFORMATTER, STRING_FORMATTER
from ._readers import FILE_LINE_READER, INPUTSTREAM_LINE_READER, LINE_READER, STRING_LINE_READER
from ._cache_structs import FOOTPRINT_GEOMETRY_CACHE_DATA, HOLE_INFO, ITEM_FIELD_CACHE_KEY, ITEM_SELECTOR_LAYER_CACHE_KEY, PTR_LAYER_CACHE_KEY, PTR_PTR_CACHE_KEY, PTR_PTR_LAYER_CACHE_KEY
from ._gal import GAL_SET, PLOT_PARAMS
from ._misc_functions import BOX2ISafe, SafeReadFile, UpdateUserInterface, _swig_add_metaclass, _swig_repr, _swig_setattr_nondynamic_class_variable, _swig_setattr_nondynamic_instance_variable
from ._templates import TEMPLATES
from ._plain import BASE_SET, HIGH_LIGHT_INFO, KIID_NIL_SET_RESET, VECTOR2I_EXTENDED_TYPE, CompareByUuid, _SwigNonDynamicMeta, cmp_drawings, cmp_pads, cmp_zones
from ._plot import COLOR4D, PCB_PLOT_PARAMS
from ._color import StructColors, colorRefs
from ._plotter import GetDefaultPlotExtension, GetGerberProtelExtension, PLOT_CONTROLLER, PLOTTER
from ._drill import EXCELLON_WRITER, GENDRILL_WRITER_BASE, GERBER_JOBFILE_WRITER, GERBER_WRITER, EXPORTER_VRML, IPC356D_WRITER, PLACE_FILE_EXPORTER
from ._connectivity import CN_DISJOINT_NET_ENTRY, CONNECTIVITY_DATA
from ._table import PCB_TABLE
from ._containers import BOARD_ITEM_CONTAINER, BOARD_LISTENER, DELETED_BOARD_ITEM, MARKER_BASE, PCB_MARKER, PCB_TARGET
from ._board import *
from ._export_functions import *
from ._pcb_io import *
from .plugins import *
from ._geometry import _swig_KiROUND as KiROUND

_PLUGIN_GLOBALS = ("NOT_LOADED_WIZARDS", "PLUGIN_DIRECTORIES_SEARCH", "FULL_BACK_TRACE")


def __getattr__(name):
    if name in _PLUGIN_GLOBALS:
        return getattr(_plugins, name)
    raise AttributeError(f"module 'pcbnew' has no attribute '{name}'")
