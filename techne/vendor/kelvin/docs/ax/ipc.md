# The IPC API in Kelvin

`kelvin api serve FILE` answers KiCad 10.0.8's IPC API on an nng socket and prints `KICAD_API_SOCKET`, `KICAD_API_TOKEN` and `KELVIN_API_READY=1`. kicad-python and Python action plugins connect to it. This page lists each request and what differs from KiCad: the Kelvin messages, the headless server, the requests with no handler and the gaps of the `pcbnew` package. `kelvin plugin api --python` prints the functions and classes of that package.

The schemas are in `crates/api/proto`. Every Kelvin message is in `board/board_commands.proto`, package `kiapi.board.commands`. kicad-python does not ship them; `crates/api/python/pcbnew/_kelvin.py` builds them at run time.

Lengths are integers in nanometres, also inside the JSON of `KelvinQuery` and `KelvinCommand`.

## Kelvin messages

Every message except `KelvinCheckedSave` has a `header` (`ItemHeader`) that names the open board. A header that names no PCB document, or another board, answers `AS_UNHANDLED`. `KelvinCheckedSave` takes a `document` (`DocumentSpecifier`) in the same place, and a document that is not the open board is `AS_BAD_REQUEST`.

| Message | Request fields after `header` | Answer | Engine operation | `pcbnew` callers |
| --- | --- | --- | --- | --- |
| `KelvinCommand` | `name`, `arguments` (JSON object as text) | `Empty` | the edit command that `name` gives | `SaveBoard`, `FOOTPRINT.GetField` |
| `KelvinQuery` | `name`, `arguments` (JSON object as text) | `KelvinQueryResponse.result` (JSON as text) | none: the read set of the `pcbnew` package | connectivity, geometry, net class and library reads |
| `KelvinFillZones` | `zones` (KIID list) | `Empty` | `zone.fill_selected` | `ZONE_FILLER.Fill` of a part of the zones |
| `KelvinMoveItems` | `items` (KIID list), `delta` (Vector2) | `KelvinMoveItemsResponse` | no single operation: it moves the typed items | `BOARD_ITEM.Move`, `FOOTPRINT.SetPosition`, `EDA_SHAPE_SET.Move` |
| `KelvinRotateItems` | `items`, `center` (Vector2), `angle` (Angle), `set_orientation` | `KelvinMoveItemsResponse` | no single operation: it turns the typed items | `BOARD_ITEM.Rotate`, `FOOTPRINT.Rotate`, `FOOTPRINT.SetOrientationDegrees`, `EDA_SHAPE_SET.Rotate` |
| `KelvinSetItemSettings` | `item` (KIID), `text_box`, `dimension_units` | `Empty` | none: kept for the next `CreateItems` or `UpdateItems` | the flush that writes changed text boxes and dimensions |
| `KelvinMergePrimitives` | `pad` (KIID), `layer`, `error_outside` | `KelvinMergePrimitivesResponse.merged` | none: a read | none (`PAD.MergePrimitivesAsPolygon` uses `KelvinQuery`) |
| `KelvinGetArcCenters` | none | `KelvinArcCentersResponse.arcs` | none: a read | reads of the stored centre of an arc |
| `KelvinExportSpecctraDsn` | `path` (the PCB name inside the text) | `KelvinSpecctraDsnResponse.text` | `board.export_specctra_dsn` | `ExportSpecctraDSN` |
| `KelvinImportSpecctraSession` | `text` | `Empty` | `board.import_specctra_session` | `ImportSpecctraSES` |
| `KelvinOptimizeTracks` | optional `items` (KIID list) or `nets` (text list), `effort`, `remove_loops` | `KelvinOptimizeTracksResponse` (line counts, `changed`, `removed`) | `board.optimize_tracks` | none |
| `KelvinCheckedSave` | `document`, optional `expected_rules` (JSON text) and `refill` (boolean) | `Empty` | checks and saves the open design | `pcbnew.KelvinCheckedSave(board)` |

`KelvinCheckedSave` is `SaveDocument` behind the check of `do {save}`. A held save answers `AS_BAD_REQUEST` with the reasons, and a server whose host installed no check answers `AS_UNIMPLEMENTED`. Neither writes a file. `kelvin api serve` and the Kelvin app install the check. `SaveDocument` is not checked. Finish your own open commit with `EndCommit` first. A checked save refuses to run while that commit is open.

For Python, `pcbnew.KelvinCheckedSave(board)` sends pending board edits and saves the original file opened by `LoadBoard` or `GetBoard`. It returns `True` on success. On a hold, the edits stay in memory. Read `gate["blocks"]` on the raised `kipy.errors.ApiError` if it has a `gate` attribute. Fix the cause and call the save again. For a rule change, inspect every row in `gate["rule_diff"]`. Pass the reviewed list as `expected_rules` only if all changes are intended. A different diff or an additional blocking error still holds the save. Python takes the list directly. A raw IPC request encodes it as JSON text. This operation saves the open design, including other unsaved edits. It does not write a copy or export local display preferences. `SaveBoard` keeps KiCad's ordinary save behavior.

Pass `refill=True` to update stale board pours before the checks. This leaves deliberately unfilled zones alone. A refill that changes copper has its own undo step in the open board, even if the checks then hold the save. Without this option a stale pour can block the save.

`kiapi.board.commands.KelvinTarget` is not a request. It carries a PCB target as an item of `CreateItems`, `UpdateItems` and `DeleteItems`.

To identify Kelvin, ask for `KelvinGetArcCenters` with the open board's header. Kelvin returns its arcs, including an empty list on a board without arcs. KiCad returns `AS_UNHANDLED`. Check the header first. A mismatched document can also give that status.

### When a change lands

| Request | Inside an open commit (`BeginCommit`) |
| --- | --- |
| `KelvinMoveItems`, `KelvinRotateItems` | Staged. `EndCommit` applies or drops it with the rest. |
| `KelvinCommand`, `KelvinFillZones`, `KelvinImportSpecctraSession`, `RefillZones` | Applied at once as its own undo step. Dropping the commit does not take it back. |
| `KelvinSetItemSettings` | Changes nothing until a `CreateItems` or `UpdateItems` names the item. |

`KelvinQuery` changes no board. Its `step.call` method `save` writes the STEP file that its arguments name. A query name outside the set answers `AS_BAD_REQUEST` with `unknown query`; engine queries such as `board.footprint_field_table` are not in the set. Use `kelvin mcp` or a plugin for those.

## KiCad requests

The request `board.X` is `kiapi.board.commands.X`, and `common.X` is `kiapi.common.commands.X`. A change marked `design` stays in memory until a save, and inside an open commit until `EndCommit` when the request creates, updates, deletes or flips items. `AS_UNHANDLED` answers a document of another type. "KiCad source" is the KiCad 10.0.8 file that the Kelvin handler ports. "Agent equivalent" is the operation or `kelvin.*` call that does the same, or part of it, without the IPC API. A test in `crates/api` fails when a dispatch arm has no row in this table or in the Kelvin table.

<!-- ipc-requests:start -->
| Request | Does | Documents | `kelvin api serve` | Writes | KiCad source | Agent equivalent |
| --- | --- | --- | --- | --- | --- | --- |
| `common.GetVersion` | Gets the KiCad version that Kelvin reports | any | Answered | nothing | `api_handler_common.cpp` | none |
| `common.GetKiCadBinaryPath` | Gets the path of a KiCad program such as kicad-cli | any | Answered | nothing | `api_handler_common.cpp` | none |
| `common.Ping` | Checks that the server answers | any | Answered | nothing | `api_handler_common.cpp` | none |
| `common.GetPluginSettingsPath` | Gets the settings folder of a plugin | any | Answered | creates the plugins folder in the user settings | `api_handler_common.cpp` | none |
| `common.ExpandTextVariables` | Expands text variables in strings | project, pcb | Answered | nothing | `api_handler_common.cpp` | none |
| `common.GetTextVariables` | Reads the project text variables | project | Answered | nothing | `api_handler_common.cpp` | `kelvin.setup` |
| `common.SetTextVariables` | Sets the project text variables | project | Answered | design, and the project file at once | `api_handler_common.cpp` | `text_variables.set` |
| `common.GetNetClasses` | Reads the net classes of the project | any | Answered | nothing | `api_handler_common.cpp` | `kelvin.setup` |
| `common.SetNetClasses` | Sets net class track widths, clearances and vias | any | Answered | design (project settings) | `api_handler_common.cpp` | `net_classes.merge` |
| `common.GetTextExtents` | Measures the box of a text | any | Answered | nothing | `api_handler_common.cpp` | `text.extents` |
| `common.GetTextAsShapes` | Converts text to stroke or outline shapes | any | Answered | nothing | `api_handler_common.cpp` | none |
| `common.GetOpenDocuments` | Lists the open board or schematic | pcb, sch | Answered | nothing | `api_handler_pcb.cpp` | `kelvin.documents` |
| `common.GetItems` | Lists board items by type | pcb | Answered | nothing | `api_handler_pcb.cpp` | `kelvin.items` |
| `common.GetItemsById` | Reads board items by id | pcb | Answered | nothing | `api_handler_pcb.cpp` | `kelvin.item` |
| `common.GetBoundingBox` | Gets the bounding box of board items | pcb | Answered | nothing | `api_handler_pcb.cpp` | `item.bounding_box` |
| `common.HitTest` | Tests whether a point hits an item | pcb, sch | Answered for a board; a schematic answers AS_BAD_REQUEST | nothing | `api_handler_editor.cpp` | `board.select_point` |
| `common.GetTitleBlockInfo` | Reads the board title block | pcb | Answered | nothing | `api_handler_pcb.cpp` | `setup` |
| `common.SetTitleBlockInfo` | Sets the board title block | pcb | Answered | design | `api_handler_pcb.cpp` | `board.set_title_block` |
| `common.BeginCommit` | Opens a commit that stages item changes | pcb, sch | Answered | server memory | `api_handler_editor.cpp` | none |
| `common.EndCommit` | Pushes or drops the open commit | pcb, sch | Answered | design, when the commit is pushed | `api_handler_editor.cpp` | none |
| `common.CreateItems` | Creates board items | pcb, sch | Creates on a board; a schematic refuses each item as ISC_INVALID_TYPE | design (board only) | `api_handler_pcb.cpp` | `item.add` |
| `common.UpdateItems` | Changes board items | pcb, sch | Updates on a board; a schematic refuses each item as ISC_INVALID_TYPE | design (board only) | `api_handler_pcb.cpp` | `item.set` |
| `common.DeleteItems` | Deletes board items | pcb, sch | Deletes on a board; a schematic reports each id as nonexistent | design (board only) | `api_handler_pcb.cpp` | `item.delete` |
| `common.ParseAndCreateItemsFromString` | Pastes items from KiCad file text | pcb | Answers an empty response and creates nothing | nothing | `api_handler_pcb.cpp` | `item.add` |
| `common.GetSelection` | Reads the selected items | pcb | Answered from server memory | nothing | `api_handler_pcb.cpp` | `kelvin.selection` |
| `common.AddToSelection` | Adds items to the selection | pcb | Answered from server memory | server memory | `api_handler_pcb.cpp` | none |
| `common.RemoveFromSelection` | Removes items from the selection | pcb | Answered from server memory | server memory | `api_handler_pcb.cpp` | none |
| `common.ClearSelection` | Clears the selection | pcb | Answered from server memory | server memory | `api_handler_pcb.cpp` | none |
| `common.SaveSelectionToString` | Copies the selection as KiCad file text | pcb | Answered from server memory | nothing | `api_handler_pcb.cpp` | `clipboard.copy` |
| `common.SaveDocumentToString` | Returns the board as KiCad file text | pcb | Answered | nothing | `api_handler_pcb.cpp` | none |
| `common.SaveDocument` | Saves the board and its project | pcb | Answered | design files | `api_handler_pcb.cpp` | none |
| `common.SaveCopyOfDocument` | Saves a copy of the board to another path | pcb | Answered | a board file, with its project and rules files when asked | `api_handler_pcb.cpp` | none |
| `common.RevertDocument` | Reloads the board from disk and drops unsaved changes | pcb | Answered | design | `api_handler_pcb.cpp` | none |
| `common.RunAction` | Runs an editor action by its name | pcb | AS_UNIMPLEMENTED without the Kelvin app | nothing | `api_handler_pcb.cpp` | none |
| `common.GetVariants` | Lists the design variants | pcb | Answered | nothing | `api_handler_pcb.cpp` | `variants` |
| `common.GetCurrentVariant` | Reads the current variant | pcb | Answered | nothing | `api_handler_pcb.cpp` | `variants` |
| `common.AddVariant` | Adds a design variant | pcb | Answered | design | `api_handler_pcb.cpp` | `variant.add` |
| `common.DeleteVariant` | Deletes a design variant | pcb | Answered | design | `api_handler_pcb.cpp` | `variant.delete` |
| `common.RenameVariant` | Renames a design variant | pcb | Answered | design | `api_handler_pcb.cpp` | `variant.rename` |
| `common.CopyVariant` | Copies a design variant | pcb | Answered | design | `api_handler_pcb.cpp` | `variant.copy` |
| `common.SetVariantDescription` | Sets the description of a variant | pcb | Answered | design | `api_handler_pcb.cpp` | `variant.set_description` |
| `common.SetCurrentVariant` | Switches the current variant | pcb | Answered | design | `api_handler_pcb.cpp` | `variant.set_current` |
| `board.GetBoardStackup` | Reads the board stackup | pcb | Answered | nothing | `api_handler_pcb.cpp` | `board_stackup.report` |
| `board.GetGraphicsDefaults` | Reads the default line widths and text sizes | pcb | Answered | nothing | `api_handler_pcb.cpp` | `setup` |
| `board.GetBoardEnabledLayers` | Lists the enabled layers and the copper layer count | pcb | Answered | nothing | `api_handler_pcb.cpp` | `kelvin.layers` |
| `board.SetBoardEnabledLayers` | Sets the enabled layers and the copper layer count | pcb | Answered | design | `api_handler_pcb.cpp` | `board.set_enabled_layers` |
| `board.GetBoardOrigin` | Reads the grid origin or the drill and place origin of the board | pcb | Answered | nothing | `api_handler_pcb.cpp` | `board.origin` |
| `board.SetBoardOrigin` | Sets the grid origin or the drill and place origin of the board | pcb | Answered | design | `api_handler_pcb.cpp` | `board.set_origin` |
| `board.GetBoardLayerName` | Gets the name of a layer | pcb | Answered | nothing | `api_handler_pcb.cpp` | `kelvin.layers` |
| `board.GetBoardLayerByName` | Finds a layer by its name | pcb | Answered | nothing | `api_handler_pcb.cpp` | `kelvin.layers` |
| `board.GetVisibleLayers` | Reads the visible layers | pcb | Answered from server memory | nothing | `api_handler_pcb.cpp` | `kelvin.layers` |
| `board.SetVisibleLayers` | Shows and hides layers | pcb | Answered from server memory | server memory | `api_handler_pcb.cpp` | none |
| `board.GetActiveLayer` | Reads the active layer | pcb | Answered from server memory | nothing | `api_handler_pcb.cpp` | `kelvin.layers` |
| `board.SetActiveLayer` | Sets the active layer | pcb | Answered from server memory | server memory | `api_handler_pcb.cpp` | none |
| `board.GetBoardEditorAppearanceSettings` | Reads the editor appearance settings | pcb | Answered from server memory | nothing | `api_handler_pcb.cpp` | none |
| `board.SetBoardEditorAppearanceSettings` | Sets the editor appearance settings | pcb | Answered from server memory | server memory | `api_handler_pcb.cpp` | none |
| `board.GetNets` | Lists the nets of the board | pcb | Answered | nothing | `api_handler_pcb.cpp` | `kelvin.nets` |
| `board.GetItemsByNet` | Lists the copper items of nets | pcb | Answered | nothing | `api_handler_pcb.cpp` | `board.net_items` |
| `board.GetItemsByNetClass` | Lists the copper items of net classes | pcb | Answered | nothing | `api_handler_pcb.cpp` | `kelvin.find` |
| `board.GetConnectedItems` | Lists the items connected to items | pcb | Answered | nothing | `api_handler_pcb.cpp` | `kelvin.connections` |
| `board.GetNetClassForNets` | Gets the effective net class of nets | pcb | Answered | nothing | `api_handler_pcb.cpp` | `kelvin.nets` |
| `board.GetPadShapeAsPolygon` | Gets the polygon of pads on a layer | pcb | Answered | nothing | `api_handler_pcb.cpp` | `pad.polygon` |
| `board.CheckPadstackPresenceOnLayers` | Checks on which layers a pad or via has copper | pcb | Answered | nothing | `api_handler_pcb.cpp` | `kelvin.pads` |
| `board.FlipItems` | Flips items to the other side of the board | pcb | Answered | design | `api_handler_pcb.cpp` | `board_item.flip` |
| `board.InteractiveMoveItems` | Starts an interactive move of items | pcb | AS_UNIMPLEMENTED without the Kelvin app | nothing | `api_handler_pcb.cpp` | `board_item.move_exact` |
| `board.RefillZones` | Fills all copper zones | pcb | Fills all zones; a list of zones answers AS_UNIMPLEMENTED | design | `api_handler_pcb.cpp` | `zone.fill` |
| `board.InjectDrcError` | Adds a DRC marker with a message | pcb | Answered | design | `api_handler_pcb.cpp` | `board.inject_marker` |
| `board.GetEmbeddedFiles` | Reads the files embedded in the board | pcb | Answered | nothing | `api_handler_pcb.cpp` | none |
| `board.AddEmbeddedFiles` | Embeds files in the board | pcb | Answered | design | `api_handler_pcb.cpp` | `board.set_embedded_files` |
| `board.SetEmbeddedFiles` | Replaces the files embedded in the board | pcb | Answered | design | `api_handler_pcb.cpp` | `board.set_embedded_files` |
<!-- ipc-requests:end -->

## Headless server

`kelvin api serve` has no editor window.

| Request | Answer |
| --- | --- |
| `RunAction`, `InteractiveMoveItems` | `AS_UNIMPLEMENTED`: they need the editor. In the Kelvin app they reach the editor. |
| `RefillZones` with a list of zones | `AS_UNIMPLEMENTED`, as in KiCad. Use `KelvinFillZones`. |
| Selection, visible layers, active layer, appearance | Answered from the server's memory. They are not written to the project. |

Board edits stay in memory until `SaveDocument`, `SaveCopyOfDocument` or `KelvinCheckedSave`. `SetTextVariables` writes the project file at once. To include variables in a checked save, read the current set through `setup` with page `text_variables`, merge your changes and send a `KelvinCommand` named `text_variables.set` with the full `variables` map. This stages the replacement in memory. Then send `KelvinCheckedSave`.

In the Kelvin app, the visible layers, the active layer and the appearance are those of the layer panel: a set request changes the canvas, and a get request reads what the person sees. Before `RevertDocument`, or `SetTextVariables` with `MMM_REPLACE`, the app keeps a recovery point and shows a notice with Restore. If it cannot store the recovery copy, it answers `AS_BAD_REQUEST` and changes nothing.

## Requests with no handler

The schema declares these two requests. KiCad 10.0.8 registers no handler for either, and Kelvin matches it: the status is `AS_UNHANDLED` with `no handler available for request of type <name>`, and nothing changes.

| Request | Instead |
| --- | --- |
| `kiapi.board.commands.UpdateBoardStackup` | `KelvinCommand` with `board_stackup.set` or `board_stackup.apply_preset`. The schema itself marks the message not yet implemented. |
| `kiapi.common.commands.RefreshEditor` | Nothing to send. The Kelvin app redraws after each change. |

## The `pcbnew` package in search and help

In a Python plugin, `kelvin.board.opens(nets=["GND", "/SDA"], limit=0)` returns open counts by net. To read endpoints in mm, use a positive limit up to 100 and pass `start=page["next_from"]` while the key exists. It uses the board's current copper fills.

In a Python plugin, `kelvin.connections(ref=["U1", "J*"], max_ends=8)` lists the schematic nets touching any of these parts. It reads all the requested parts together. Use `source="board"` for pads. When a net has more occupants, the matching ends come first and `more` counts the omitted ends. Omit `max_ends` for a complete list.

To run a standalone script, install `kicad-python` and add the parent directory of `pcbnew` to `PYTHONPATH`. Use `Kelvin.app/Contents/Resources/python` on macOS or `bin/python` on Windows and Linux. On macOS, run the script with `python3 -B`, because bytecode written inside `Kelvin.app` breaks its signature. `LoadBoard` and `NewBoard` start `kelvin api serve` using `KELVIN_BINARY` or the `kelvin` executable on `PATH`. A script may load the same board more than once, as in KiCad. The project lock stays until the script closes its last board of that project, so the Kelvin window cannot open the project in the meantime.

A Python plugin of `kelvin plugin test` and `kelvin plugin run` needs no path setup: the runner puts Kelvin's `pcbnew` first on `PYTHONPATH` and sets `KELVIN_BINARY`. It runs `KELVIN_PYTHON`, else the `plugin-venv` beside KiCad's settings folder, else `python3`; that Python needs `kicad-python` for `import pcbnew`. The runner holds the project lock during a real edit. Use the plugin's `kelvin` argument for that board. To inspect a different closed project, use `pcbnew.LoadBoard(path)`. In preview, Kelvin's `pcbnew` writers can only write under the run's temporary folder. Python itself can still write other files or reach a live editor. Outside preview, `SaveBoard` writes directly, without the plugin's checked save. Use `kelvin.*` to work on the board of the run.

```python
def run(kelvin, params):
    board = kelvin.find(kind="part", ref="R*", fields=["ref", "value"])
    return {"resistors": board["matches"]}
```

`kelvin plugin api --python` lists the module functions and the classes. `--python LoadBoard`, `--python BOARD` and `--python BOARD.GetFootprints` print one function, the methods of one class with the inherited ones, or one method, with the reason from the gap table below where there is one. `search` finds a module function when the query names `pcbnew`, `python` or the function, such as `LoadBoard`. For a specific class or inherited method, search for `pcbnew.BOARD` or `BOARD.GetFootprints`. Class results list ten methods per page. Constants are not listed, and the package carries almost no docstrings.

The list is `crates/ax/src/ax/ipc_docs/pcbnew_index.tsv`, compiled into the program. Regenerate it with `python tools/ax/pcbnew_index.py` after a change of the package; a test in `crates/ax` fails when it is stale.

## Gaps of the `pcbnew` package

These methods raise `NotImplementedError`. A name such as `ask` or `_unsupported` is a shared helper; the middle column names the module that holds it. A test in `crates/api` fails when the package gains or loses a site and this table does not follow.

<!-- pcbnew-gaps:start -->
| Module | Method | Why it raises |
| --- | --- | --- |
| `_board.py` | `SaveBoard` | Raises for a board that was not loaded from a file. |
| `_color.py` | `COLOR4D.ToColour` | wxColour is not provided. |
| `_containers.py` | `BOARD_ITEM_CONTAINER.Add` | The abstract container has no Add. |
| `_containers.py` | `BOARD_ITEM_CONTAINER.Delete` | The abstract container has no Delete. |
| `_containers.py` | `BOARD_ITEM_CONTAINER.Remove` | The abstract container has no Remove. |
| `_containers.py` | `MARKER_BASE.GetSeverity` | Needs an RC_ITEM. |
| `_containers.py` | `MARKER_BASE.GetUUID` | Needs an RC_ITEM. |
| `_containers.py` | `MARKER_BASE.HitTestMarker` | Not provided. |
| `_containers.py` | `MARKER_BASE.ShapeToPolygon` | Not provided. |
| `_containers.py` | `PCB_MARKER.DeserializeFromString` | Needs an RC_ITEM. |
| `_containers.py` | `PCB_MARKER.GetColorLayer` | Needs an RC_ITEM. |
| `_containers.py` | `PCB_MARKER.GetPath` | Needs an RC_ITEM. |
| `_containers.py` | `PCB_MARKER.GetShapes` | Needs an RC_ITEM. |
| `_containers.py` | `PCB_MARKER.SerializeToString` | Needs an RC_ITEM. |
| `_containers.py` | `PCB_MARKER.SetPath` | Needs an RC_ITEM. |
| `_containers.py` | `PCB_MARKER.SetZoom` | Needs an RC_ITEM. |
| `_containers.py` | `PCB_MARKER.__init__` | A marker cannot be constructed: it needs an RC_ITEM. |
| `_containers.py` | `PCB_TARGET.TransformShapeToPolygon` | Cannot ignore the line width. |
| `_eda_shape.py` | `EDA_SHAPE.GetCornersInSequence` | Only for angles that are multiples of 90 degrees. |
| `_eda_shape_set.py` | `EDA_SHAPE_SET.GetCorners` | Raises for shape kinds without corners. |
| `_eda_text_set.py` | `EDA_TEXT_SET._text_box` | `GetTextBox` of rotated text boxes and dimensions, of a field with text variables or escape sequences, and of one line of a field. |
| `_eda_text_set.py` | `EDA_TEXT_SET._field_text_box` | Field geometry needs a board and literal text without variables or escape sequences. |
| `_export_functions.py` | `InvokeCopperZonesEditor` | Needs the zone dialog of the editor window. |
| `_export_functions.py` | `InvokeNonCopperZonesEditor` | Needs the zone dialog of the editor window. |
| `_export_functions.py` | `InvokeRuleAreaEditor` | Needs the zone dialog of the editor window. |
| `_export_functions.py` | `PlotDrawingSheet` | Needs a PLOTTER that draws into the engine. |
| `_item_geometry.py` | `ask` | Item geometry reads (hit tests, polygons) need a board loaded from a file. |
| `_items.py` | `BOARD_ITEM.Flip` | Not for an item inside a footprint, or without a board. |
| `_items.py` | `BOARD_ITEM.Rotate` | Not for an item inside a footprint, or without a board. |
| `_items_board_extra.py` | `BOARD_ITEM_EXTRA.GetStroke` | Only for item classes that have a stroke. |
| `_items_board_extra.py` | `BOARD_ITEM_EXTRA.SetLayerSet` | Takes a set of exactly one layer. |
| `_items_board_extra.py` | `BOARD_ITEM_EXTRA.SetStroke` | Only for item classes that have a stroke. |
| `_items_board_extra.py` | `BOARD_ITEM_EXTRA._hit_test` | Some `HitTest` call forms are not ported. |
| `_items_board_extra.py` | `BOARD_ITEM_EXTRA._item_query` | Item reads that need an item of a board. |
| `_maps.py` | `_SwigAssociative._entries` | Abstract hook: every provided map class defines it. |
| `_pcb_io.py` | `PCB_IO.LoadBoard` | Use `pcbnew.LoadBoard`. |
| `_pcb_io.py` | `PCB_IO.SaveBoard` | Use `pcbnew.SaveBoard`. |
| `_pcb_io.py` | `PCB_IO._kicad` | Library reads through a plugin of another format. |
| `_pcb_io.py` | `PCB_IO_KICAD_SEXPR.DoLoad` | Use `pcbnew.LoadBoard`. |
| `_pcb_io.py` | `PCB_IO_KICAD_SEXPR.FootprintEnumerate` | The form with an output list. |
| `_pcb_io.py` | `PCB_IO_KICAD_SEXPR.Format` | No single-item formatter. |
| `_pcb_io.py` | `PCB_IO_KICAD_SEXPR.FormatBoardToFormatter` | Use `pcbnew.SaveBoard`. |
| `_pcb_io.py` | `PCB_IO_KICAD_SEXPR.Parse` | No single-item parser. |
| `_pcb_io.py` | `PCB_IO_MGR.ConvertLibrary` | Needs the library plugins of other formats. |
| `_pcb_io.py` | `PCB_IO_MGR.Load` | Use `pcbnew.LoadBoard`. |
| `_pcb_io.py` | `PCB_IO_MGR.Save` | Use `pcbnew.SaveBoard`. |
| `_plotter.py` | `PLOT_CONTROLLER._plot` | Plots only Gerber, SVG, PDF, PostScript and DXF. |
| `_readers.py` | `LINE_READER.ReadLine` | Abstract hook: every provided reader class defines it. |
| `_shape_base.py` | `SHAPE.BBox` | The base class: a shape class that does not override it raises. |
| `_shape_base.py` | `SHAPE.Clone` | The base class: a shape class that does not override it raises. |
| `_shape_base.py` | `SHAPE.IsSolid` | The base class: a shape class that does not override it raises. |
| `_shape_base.py` | `SHAPE.Move` | The base class: a shape class that does not override it raises. |
| `_shape_base.py` | `SHAPE.Rotate` | The base class: a shape class that does not override it raises. |
| `_shape_base.py` | `SHAPE.TransformToPolygon` | The base class: a shape class that does not override it raises. |
| `_shape_engine.py` | `descriptor` | Shape queries of a shape class with no engine form. |
| `_shape_engine.py` | `engine_collide` | The minimum translation vector of some shape pairs. |
| `_shape_ops.py` | `_unsupported` | Shape operations of a shape class that is not ported. |
| `_table.py` | `PCB_TABLE.AddCell` | Needs PCB_TABLECELL. |
| `_table.py` | `PCB_TABLE.Autosize` | Needs the text polygons of each cell, which no board query returns. |
| `_table.py` | `PCB_TABLE.ClearCells` | Not provided. |
| `_table.py` | `PCB_TABLE.Compare` | Not provided. |
| `_table.py` | `PCB_TABLE.DeleteMarkedCells` | Not provided. |
| `_table.py` | `PCB_TABLE.Deserialize` | Not provided. |
| `_table.py` | `PCB_TABLE.DrawBorders` | Needs a drawing callback. |
| `_table.py` | `PCB_TABLE.Serialize` | Not provided. |
| `_table.py` | `PCB_TABLE.TransformGraphicItemsToPolySet` | Not provided. |
| `_zone_fill.py` | `ZONE_FILLER.Fill` | Fills only zones of a board that was loaded from a file. |
| `plugins.py` | `FootprintWizardPlugin.GetValue` | Abstract hook: a footprint wizard defines it. |
<!-- pcbnew-gaps:end -->


## Footprint wizards

Kelvin can load the Python base classes for footprint wizards. It does not run their generation hooks. Look for `footprint_wizard` in `kelvin plugin list` or `kelvin plugin test`. A plugin folder without a manifest may appear under `footprint_wizards`. The scan reads source and can miss aliases. To generate a supported package directly, use `footprint.new` with `package`.
