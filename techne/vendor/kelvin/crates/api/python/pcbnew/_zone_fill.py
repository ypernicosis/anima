class ZONE_FILLER:
    def __init__(self, aBoard):
        from ._board import BOARD

        if not isinstance(aBoard, BOARD):
            raise TypeError("in method 'new_ZONE_FILLER', argument 1 of type 'BOARD *'")
        self._board = aBoard
        self._reporter = None

    def Fill(self, zones, check=False, parent=None):
        board = self._board
        board._flush()
        requested = {zone.m_Uuid.AsString() for zone in zones}
        known = {zone.m_Uuid.AsString() for zone in board.Zones()}
        if not requested <= known:
            raise NotImplementedError("ZONE_FILLER.Fill fills zones of the board only")
        if board._session is None:
            raise NotImplementedError("ZONE_FILLER.Fill needs a board that is loaded from a file")
        if requested == known:
            board._session.refill_zones()
        elif requested:
            board._session.fill_zones(sorted(requested))
        board._edited = True
        board._cache.pop("zones", None)
        board._refresh()
        return True

    def SetProgressReporter(self, reporter):
        if reporter is not None:
            raise TypeError("in method 'ZONE_FILLER_SetProgressReporter', argument 2 of type 'PROGRESS_REPORTER *'")
        self._reporter = reporter

    def IsDebug(self):
        return False

    def GetProgressReporter(self):
        return self._reporter
