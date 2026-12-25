from ._misc_functions import _swig_setattr_nondynamic_class_variable


class _SwigNonDynamicMeta(type):
    __setattr__ = _swig_setattr_nondynamic_class_variable(type.__setattr__)


class _Plain:
    thisown = True
    __swig_type__ = None

    def __repr__(self):
        name = self.__swig_type__ or type(self).__name__
        return f"<pcbnew.{type(self).__name__}; proxy of <Swig Object of type '{name} *' at 0x{id(self):x}> >"


class _Opaque:
    thisown = True

    def __init__(self, *arguments):
        raise AttributeError("No constructor defined")


class CompareByUuid(_Plain):
    pass


class KIID_NIL_SET_RESET(_Plain):
    pass


class VECTOR2I_EXTENDED_TYPE(_Plain):
    __swig_type__ = "VECTOR2_TRAITS< int >"


class cmp_drawings(_Plain):
    __swig_type__ = "FOOTPRINT::cmp_drawings"


class cmp_pads(_Plain):
    __swig_type__ = "FOOTPRINT::cmp_pads"


class cmp_zones(_Plain):
    __swig_type__ = "FOOTPRINT::cmp_zones"


class BASE_SET(_Opaque):
    pass


class HIGH_LIGHT_INFO(_Opaque):
    pass
