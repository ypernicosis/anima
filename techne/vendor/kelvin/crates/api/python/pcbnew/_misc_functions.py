import os


def _swig_repr(self):
    try:
        strthis = "proxy of " + self.this.__repr__()
    except Exception:
        strthis = ""
    return "<%s.%s; %s >" % (self.__class__.__module__, self.__class__.__name__, strthis)


def _swig_setattr_nondynamic_instance_variable(set):
    def set_instance_attr(self, name, value):
        if name == "this":
            set(self, name, value)
        elif name == "thisown":
            self.this.own(value)
        elif hasattr(self, name) and isinstance(getattr(type(self), name), property):
            set(self, name, value)
        else:
            raise AttributeError("You cannot add instance attributes to %s" % self)

    return set_instance_attr


def _swig_setattr_nondynamic_class_variable(set):
    def set_class_attr(cls, name, value):
        if hasattr(cls, name) and not isinstance(getattr(cls, name), property):
            set(cls, name, value)
        else:
            raise AttributeError("You cannot add class attributes to %s" % cls)

    return set_class_attr


def _swig_add_metaclass(metaclass):
    def wrapper(cls):
        return metaclass(cls.__name__, cls.__bases__, cls.__dict__.copy())

    return wrapper


def UpdateUserInterface():
    return None


def BOX2ISafe(*arguments):
    raise TypeError("Wrong number or type of arguments for overloaded function 'BOX2ISafe'.")


def SafeReadFile(aFilePath, aReadType):
    path = str(aFilePath)
    if not os.path.isfile(path):
        raise RuntimeError(f"File '{path}' does not exist.")
    try:
        with open(path, "rb") as handle:
            data = handle.read()
    except OSError:
        raise RuntimeError(f"Cannot open file '{path}'.") from None
    if os.name == "nt":
        data = data.split(b"\x1a")[0].replace(b"\r\n", b"\n")
    contents = ""
    if len(data) < 2 or data[1] == 0:
        try:
            contents = data.decode("utf-16-le")
        except UnicodeDecodeError:
            contents = ""
    else:
        try:
            contents = data.decode("utf-8")
        except UnicodeDecodeError:
            contents = ""
    if not contents:
        contents = _decode_cp1252(data)
    if not contents:
        raise RuntimeError(f"Unable to read file '{path}'.")
    return contents.replace("\r\r\n", "\n")


def _decode_cp1252(data):
    try:
        return data.decode("utf-8")
    except UnicodeDecodeError:
        return data.decode("cp1252", errors="replace")
