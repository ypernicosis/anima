import hashlib
import os

from ._maps import wxString

NIL_TEXT = "00000000-0000-0000-0000-000000000000"
_NAMESPACE = bytes.fromhex("8b8b58e23d214a249dcf42e0f14001a2")
_HEX_DIGITS = "0123456789abcdefABCDEF"
_UINT32_LIMIT = 2**32


class _MersenneTwister:
    def __init__(self, seed):
        self._state = [0] * 624
        self._state[0] = seed & 0xFFFFFFFF
        for index in range(1, 624):
            previous = self._state[index - 1]
            self._state[index] = (1812433253 * (previous ^ (previous >> 30)) + index) & 0xFFFFFFFF
        self._index = 624

    def next(self):
        if self._index >= 624:
            for index in range(624):
                mixed = (self._state[index] & 0x80000000) | (self._state[(index + 1) % 624] & 0x7FFFFFFF)
                value = self._state[(index + 397) % 624] ^ (mixed >> 1)
                if mixed & 1:
                    value ^= 0x9908B0DF
                self._state[index] = value
            self._index = 0
        value = self._state[self._index]
        self._index += 1
        value ^= value >> 11
        value ^= (value << 7) & 0x9D2C5680
        value ^= (value << 15) & 0xEFC60000
        value ^= value >> 18
        return value & 0xFFFFFFFF


_generator = _MersenneTwister(int.from_bytes(os.urandom(4), "little"))
_create_nil_uuids = False


def _random_uuid():
    data = bytearray(16)
    word = 0
    for index in range(16):
        if index % 4 == 0:
            word = _generator.next()
        data[index] = (word >> ((index % 4) * 8)) & 0xFF
    data[8] = (data[8] & 0xBF) | 0x80
    data[6] = (data[6] & 0x4F) | 0x40
    return bytes(data)


def _string_generator(text):
    position = 0

    def next_character():
        nonlocal position
        if position >= len(text):
            raise ValueError
        character = text[position]
        position += 1
        return character

    def value_of(character):
        if character not in _HEX_DIGITS:
            raise ValueError
        return int(character, 16)

    character = next_character()
    has_open_brace = character == "{"
    if has_open_brace:
        character = next_character()
    has_dashes = False
    data = bytearray(16)
    for index in range(16):
        if index != 0:
            character = next_character()
        if index == 4:
            has_dashes = character == "-"
            if has_dashes:
                character = next_character()
        elif index in (6, 8, 10) and has_dashes:
            if character != "-":
                raise ValueError
            character = next_character()
        high = value_of(character)
        character = next_character()
        data[index] = (high << 4) | value_of(character)
    if has_open_brace and next_character() != "}":
        raise ValueError
    if position != len(text):
        raise ValueError
    return bytes(data)


def _from_string(text):
    if text and len(text) <= 8 and all(character in _HEX_DIGITS for character in text):
        data = bytearray(16)
        for index in range(4):
            start = len(text) - 8 + index * 2
            end = start + 2
            start = max(0, start)
            octet = text[start : start + max(0, end - start)]
            data[index + 12] = int(octet, 16) if octet else 0
        return bytes(data)
    try:
        return _string_generator(text)
    except ValueError:
        return _random_uuid()


def _text_argument(value):
    if isinstance(value, bytes):
        return value.decode("utf-8")
    return str(value)


class KIID:
    thisown = True

    def __init__(self, *arguments):
        if len(arguments) > 1:
            raise TypeError(f"new_KIID expected at most 1 arguments, got {len(arguments)}")
        if not arguments:
            self._data = bytes(16) if _create_nil_uuids else _random_uuid()
            return
        argument = arguments[0]
        if isinstance(argument, int):
            self._data = bytes(16)
        elif isinstance(argument, wxString):
            self._data = _from_string(str(argument))
        elif isinstance(argument, (str, bytes)):
            self._data = _from_string(_text_argument(argument))
        else:
            raise TypeError("in method 'new_KIID', argument 1 of type 'char const *'")

    @classmethod
    def _unset(cls):
        instance = cls.__new__(cls)
        instance._data = None
        return instance

    def _copy(self):
        instance = KIID.__new__(KIID)
        instance._data = self._data
        return instance

    def _bytes(self):
        return self._data if self._data is not None else bytes(16)

    def AsString(self):
        if self._data is None:
            return ""
        text = self._data.hex()
        return "-".join((text[:8], text[8:12], text[12:16], text[16:20], text[20:]))

    AsStdString = AsString

    def Hash(self):
        if not isinstance(self, KIID):
            raise TypeError("in method 'KIID_Hash', argument 1 of type 'KIID const *'")
        mask = (1 << 64) - 1
        data = self._bytes()
        value = 0
        for offset in range(0, 16, 4):
            value = ((value + int.from_bytes(data[offset:offset + 4], "little")) * 0xD96AAA55) & mask
            value ^= value >> 16
        value = (value * 0x7DF954AB) & mask
        return value ^ (value >> 16)

    def IsLegacyTimestamp(self):
        return not any(self._bytes()[8:12])

    def AsLegacyTimestamp(self):
        return int.from_bytes(self._bytes()[12:16], "big")

    def AsLegacyTimestampString(self):
        return f"{self.AsLegacyTimestamp():08X}"

    def Clone(self, aUUID):
        if not isinstance(aUUID, KIID):
            raise TypeError("in method 'KIID_Clone', argument 2 of type 'KIID const &'")
        self._data = aUUID._data

    def ConvertTimestampToUuid(self):
        if not isinstance(self, KIID):
            raise TypeError("in method 'KIID_ConvertTimestampToUuid', argument 1 of type 'KIID *'")
        if self.IsLegacyTimestamp():
            self._data = _random_uuid()

    def Increment(self):
        data = bytearray(self._bytes())
        for index in range(15, -1, -1):
            data[index] = (data[index] + 1) & 0xFF
            if data[index] != 0:
                break
        self._data = bytes(data)

    @staticmethod
    def Combine(aFirst, aSecond):
        for position, value in ((1, aFirst), (2, aSecond)):
            if not isinstance(value, KIID):
                raise TypeError(f"in method 'KIID_Combine', argument {position} of type 'KIID const &'")
        result = KIID(0)
        result._data = bytes(first ^ second for first, second in zip(aFirst._bytes(), aSecond._bytes()))
        return result

    @staticmethod
    def FromName(aName):
        if not isinstance(aName, str):
            raise TypeError("in method 'KIID_FromName', argument 1 of type 'std::string const &'")
        digest = bytearray(hashlib.sha1(_NAMESPACE + aName.encode("utf-8")).digest()[:16])
        digest[6] = (digest[6] & 0x0F) | 0x50
        digest[8] = (digest[8] & 0x3F) | 0x80
        result = KIID(0)
        result._data = bytes(digest)
        return result

    @staticmethod
    def SniffTest(aCandidate):
        text = _text_argument(aCandidate)
        return len(text) == len(NIL_TEXT) and all(character in _HEX_DIGITS or character == "-" for character in text)

    @staticmethod
    def CreateNilUuids(aNil=True):
        global _create_nil_uuids
        if not isinstance(aNil, bool):
            raise TypeError("in method 'KIID_CreateNilUuids', argument 1 of type 'bool'")
        _create_nil_uuids = aNil

    @staticmethod
    def SeedGenerator(aSeed):
        global _generator
        if not isinstance(aSeed, int):
            raise TypeError("in method 'KIID_SeedGenerator', argument 1 of type 'unsigned int'")
        if not 0 <= aSeed < _UINT32_LIMIT:
            raise OverflowError("in method 'KIID_SeedGenerator', argument 1 of type 'unsigned int'")
        _generator = _MersenneTwister(aSeed)

    def __eq__(self, other):
        return isinstance(other, KIID) and self._data == other._data

    def __ne__(self, other):
        return not self == other

    def __lt__(self, other):
        if not isinstance(other, KIID):
            return NotImplemented
        return self._bytes() < other._bytes()

    __hash__ = None

    def __repr__(self):
        return f"<pcbnew.KIID; proxy of <Swig Object of type 'KIID *' at 0x{id(self):x}> >"
