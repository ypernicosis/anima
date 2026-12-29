extends SceneTree
## Script de bake do godot_ponte: instancia uma cena Godot em runtime, espera o
## _ready()/módulos construírem e grava a árvore resultante em JSON + malhas
## procedurais em GLB + texturas de runtime em PNG, tudo em res://.anima_bake/.
## Roda sempre em cópia temporária do projeto (nunca no original).
##
## Uso: Godot --headless --path <copia> -s res://.anima_bake.gd -- <cena res://...>

const OUT := "res://.anima_bake"

var _nodes: Array = []
var _materials: Dictionary = {}
var _material_list: Array = []
var _tex_cache: Dictionary = {}
var _mesh_cache: Dictionary = {}
var _root_res := ""
var _ui_ignored := 0
var _non3d_ignored := 0
var _warnings: Array = []


func _init() -> void:
	_run.call_deferred()


func _aviso(msg: String) -> void:
	if not _warnings.has(msg):
		_warnings.append(msg)


func _safe(s: String) -> String:
	var out := ""
	for ch in s:
		var c: int = ch.unicode_at(0)
		if (c >= 48 and c <= 57) or (c >= 65 and c <= 90) or (c >= 97 and c <= 122) or c == 95 or c == 45:
			out += ch
		else:
			out += "_"
	if out == "":
		out = "x"
	if out.length() > 60:
		out = out.substr(0, 60)
	return out


func _decompose(t: Transform3D) -> Array:
	var b := t.basis
	var s := b.get_scale()
	var q := b.orthonormalized().get_rotation_quaternion()
	return [t.origin.x, t.origin.y, t.origin.z, q.x, q.y, q.z, q.w, s.x, s.y, s.z]


func _preparar_dir(p: String) -> bool:
	var abs_path := ProjectSettings.globalize_path(p)
	var err := DirAccess.make_dir_recursive_absolute(abs_path)
	return err == OK or DirAccess.dir_exists_absolute(abs_path)


func _tex_ref(tex: Texture2D) -> String:
	if tex == null:
		return ""
	var id := tex.get_instance_id()
	if _tex_cache.has(id):
		return str(_tex_cache[id])
	var ref := ""
	var rp := str(tex.resource_path)
	if rp.begins_with("res://") and FileAccess.file_exists(rp):
		ref = "res:" + rp
	else:
		var img: Image = tex.get_image()
		if img == null:
			_aviso("textura sem imagem: %s" % str(tex.resource_name))
		else:
			if img.is_compressed():
				img.decompress()
			if img.get_format() != Image.FORMAT_RGBA8:
				img.convert(Image.FORMAT_RGBA8)
			var rel := "tex/%d_%s.png" % [id, _safe(str(tex.resource_name))]
			var err := img.save_png(ProjectSettings.globalize_path(OUT + "/" + rel))
			if err == OK:
				ref = "baked:" + rel
			else:
				_aviso("falha ao salvar textura %s (erro %d)" % [rel, err])
	_tex_cache[id] = ref
	return ref


func _mat_ref(mat: Material) -> int:
	if mat == null:
		return -1
	var id := mat.get_instance_id()
	if _materials.has(id):
		return int(_materials[id])
	var idx := _material_list.size()
	_materials[id] = idx
	var d := {
		"class": mat.get_class(),
		"name": str(mat.resource_name),
		"resource_path": str(mat.resource_path),
		"albedo": [1.0, 1.0, 1.0, 1.0],
		"metallic": 0.0,
		"roughness": 1.0,
		"emission": [0.0, 0.0, 0.0],
		"albedo_tex": "",
		"normal_tex": "",
		"roughness_tex": "",
		"metallic_tex": "",
		"ao_tex": "",
		"shader": "",
		"params": {},
		"triplanar": false,
		"vertex_color": false,
		"transparent": false,
	}
	if mat is BaseMaterial3D:
		var b: BaseMaterial3D = mat
		var ac := b.albedo_color
		d["albedo"] = [ac.r, ac.g, ac.b, ac.a]
		d["metallic"] = b.metallic
		d["roughness"] = b.roughness
		if b.emission_enabled:
			var e := b.emission
			var mul := b.emission_energy_multiplier
			d["emission"] = [e.r * mul, e.g * mul, e.b * mul]
		if b.albedo_texture != null:
			d["albedo_tex"] = _tex_ref(b.albedo_texture)
		if b.normal_texture != null:
			d["normal_tex"] = _tex_ref(b.normal_texture)
		if b.roughness_texture != null:
			d["roughness_tex"] = _tex_ref(b.roughness_texture)
		if b.metallic_texture != null:
			d["metallic_tex"] = _tex_ref(b.metallic_texture)
		if b.ao_enabled and b.ao_texture != null:
			d["ao_tex"] = _tex_ref(b.ao_texture)
		if b is ORMMaterial3D:
			var o: ORMMaterial3D = b
			if o.orm_texture != null:
				var orm := _tex_ref(o.orm_texture)
				if str(d["roughness_tex"]) == "":
					d["roughness_tex"] = orm
				if str(d["ao_tex"]) == "":
					d["ao_tex"] = orm
		d["triplanar"] = b.uv1_triplanar
		d["vertex_color"] = b.vertex_color_use_as_albedo
		d["transparent"] = b.transparency != BaseMaterial3D.TRANSPARENCY_DISABLED
	elif mat is ShaderMaterial:
		var sm: ShaderMaterial = mat
		if sm.shader != null:
			d["shader"] = str(sm.shader.resource_path)
			var params := {}
			for pn in sm.shader.get_shader_uniform_list():
				var pname := str(pn.get("name", ""))
				if pname == "":
					continue
				var val: Variant = sm.get_shader_parameter(pname)
				if val == null:
					continue
				if val is Color:
					params[pname] = [val.r, val.g, val.b, val.a]
				elif val is float or val is int or val is bool:
					params[pname] = val
				elif val is Vector2:
					params[pname] = [val.x, val.y]
				elif val is Vector3:
					params[pname] = [val.x, val.y, val.z]
				elif val is Vector4:
					params[pname] = [val.x, val.y, val.z, val.w]
				elif val is Texture2D:
					params[pname] = _tex_ref(val)
			d["params"] = params
			for ck in ["albedo", "color", "cor", "base_color", "cor_media", "cor_rasa", "tint"]:
				if params.has(ck):
					var v = params[ck]
					if v is Array and v.size() >= 3:
						var a4: float = 1.0
						if v.size() >= 4:
							a4 = float(v[3])
						d["albedo"] = [float(v[0]), float(v[1]), float(v[2]), a4]
						break
	_material_list.append(d)
	return idx


func _prim_info(m: Mesh) -> Dictionary:
	if m is BoxMesh:
		var b: BoxMesh = m
		return {"type": "BoxMesh", "size": [b.size.x, b.size.y, b.size.z]}
	if m is SphereMesh:
		var s: SphereMesh = m
		return {"type": "SphereMesh", "radius": s.radius, "height": s.height}
	if m is PlaneMesh:
		var p: PlaneMesh = m
		return {"type": "PlaneMesh", "size": [p.size.x, p.size.y]}
	if m is CapsuleMesh:
		var c: CapsuleMesh = m
		return {"type": "CapsuleMesh", "radius": c.radius, "height": c.height}
	return {}


func _export_mesh(m: Mesh) -> String:
	var key := m.get_instance_id()
	if _mesh_cache.has(key):
		return str(_mesh_cache[key])
	var copia: Mesh = m.duplicate()
	if copia is ArrayMesh:
		var am: ArrayMesh = copia
		for s in am.get_surface_count():
			am.surface_set_material(s, null)
	elif copia is PrimitiveMesh:
		(copia as PrimitiveMesh).material = null
	var holder := MeshInstance3D.new()
	holder.mesh = copia
	var doc := GLTFDocument.new()
	var state := GLTFState.new()
	var err := doc.append_from_scene(holder, state)
	var rel := ""
	if err == OK:
		var buf := doc.generate_buffer(state)
		if buf.size() > 0:
			rel = "glb/m_%d.glb" % key
			var f := FileAccess.open(ProjectSettings.globalize_path(OUT + "/" + rel), FileAccess.WRITE)
			if f != null:
				f.store_buffer(buf)
				f.close()
			else:
				rel = ""
				_aviso("não consegui gravar malha %d" % key)
		else:
			_aviso("malha %d exportou vazia" % key)
	else:
		_aviso("GLTFDocument falhou para malha %d (erro %d)" % [key, err])
	holder.free()
	_mesh_cache[key] = rel
	return rel


func _emitir(n: Node3D, parent_idx: int, glb_root: bool) -> int:
	var cls := n.get_class()
	var d := {
		"name": str(n.name),
		"class": cls,
		"parent": parent_idx,
		"transform": _decompose(n.transform),
		"visible": n.visible,
		"script": "",
		"glb": "",
		"mesh": null,
		"material": -1,
		"materials": [],
		"camera": null,
		"light": null,
		"collision": null,
		"multimesh": null,
		"extra": null,
	}
	var sc = n.get_script()
	if sc != null and sc is Script and str(sc.resource_path).begins_with("res://"):
		d["script"] = str(sc.resource_path)
	if glb_root:
		d["glb"] = str(n.scene_file_path)
		_nodes.append(d)
		return _nodes.size() - 1
	if n is MeshInstance3D:
		var mi: MeshInstance3D = n
		var m: Mesh = mi.mesh
		if m != null:
			var prim := _prim_info(m)
			if not prim.is_empty():
				d["mesh"] = {"kind": "primitive", "prim": prim}
			else:
				var rel := _export_mesh(m)
				if rel != "":
					d["mesh"] = {"kind": "baked", "file": rel}
			var mats: Array = []
			if mi.material_override != null:
				d["material"] = _mat_ref(mi.material_override)
			else:
				for s in m.get_surface_count():
					var mm := mi.get_active_material(s)
					mats.append(_mat_ref(mm) if mm != null else -1)
				if mats.size() > 0:
					d["material"] = int(mats[0])
			d["materials"] = mats
	elif n is MultiMeshInstance3D:
		var mmi: MultiMeshInstance3D = n
		if mmi.multimesh != null:
			var mres := ""
			if mmi.multimesh.mesh != null:
				mres = str(mmi.multimesh.mesh.resource_path)
			d["multimesh"] = {"instances": mmi.multimesh.instance_count, "mesh": mres}
	elif n is Camera3D:
		var cam: Camera3D = n
		var proj := "perspective"
		var pe := int(cam.projection)
		if pe == 1:
			proj = "orthogonal"
		elif pe == 2:
			proj = "frustum"
		d["camera"] = {
			"fov": cam.fov,
			"near": cam.near,
			"far": cam.far,
			"current": bool(cam.current),
			"projection": proj,
			"size": cam.size,
		}
	elif n is DirectionalLight3D or n is OmniLight3D or n is SpotLight3D:
		var lc: Color = n.light_color
		var kind := "directional"
		var range_v := 0.0
		var angle_v := 0.0
		if n is OmniLight3D:
			kind = "omni"
			range_v = n.omni_range
		elif n is SpotLight3D:
			kind = "spot"
			range_v = n.spot_range
			angle_v = n.spot_angle
		d["light"] = {
			"kind": kind,
			"color": [lc.r, lc.g, lc.b],
			"energy": float(n.light_energy),
			"shadow": bool(n.shadow_enabled),
			"range": range_v,
			"angle": angle_v,
		}
	elif n is CollisionShape3D:
		var cs: CollisionShape3D = n
		var sh: Shape3D = cs.shape
		if sh is BoxShape3D:
			var bs: BoxShape3D = sh
			d["collision"] = {"shape": "box", "size": [bs.size.x, bs.size.y, bs.size.z]}
		elif sh is SphereShape3D:
			var ss: SphereShape3D = sh
			d["collision"] = {"shape": "sphere", "radius": ss.radius}
		elif sh is CapsuleShape3D:
			var cp: CapsuleShape3D = sh
			d["collision"] = {"shape": "capsule", "radius": cp.radius, "height": cp.height}
		elif sh is CylinderShape3D:
			var cy: CylinderShape3D = sh
			d["collision"] = {"shape": "cylinder", "radius": cy.radius, "height": cy.height}
		elif sh is WorldBoundaryShape3D:
			d["collision"] = {"shape": "world_boundary"}
		elif sh is ConcavePolygonShape3D:
			d["collision"] = {"shape": "concave_polygon"}
		elif sh is ConvexPolygonShape3D:
			d["collision"] = {"shape": "convex_polygon"}
		elif sh != null:
			d["collision"] = {"shape": "unknown", "type": sh.get_class()}
	elif n is Label3D:
		var lb: Label3D = n
		d["extra"] = {"label": lb.text}
	_nodes.append(d)
	return _nodes.size() - 1


func _processar(n: Node, parent_idx: int, is_root: bool) -> void:
	if not (n is Node3D):
		if n is CanvasLayer or n is Control or n is Window or n is SubViewport:
			_ui_ignored += 1
			return
		if n is Node:
			_non3d_ignored += 1
			for ch in n.get_children():
				_processar(ch, parent_idx, false)
		return
	var nd: Node3D = n
	if not is_root:
		var sfp := str(nd.scene_file_path)
		if sfp != "" and sfp != _root_res and (sfp.ends_with(".glb") or sfp.ends_with(".gltf")):
			_emitir(nd, parent_idx, true)
			return
	var idx := _emitir(nd, parent_idx, false)
	for ch in n.get_children():
		_processar(ch, idx, false)


func _run() -> void:
	var args := OS.get_cmdline_user_args()
	if args.size() < 1:
		print("ANIMA_BAKE_ERRO sem cena")
		quit(1)
		return
	_root_res = str(args[0])
	if not _root_res.begins_with("res://"):
		_root_res = "res://" + _root_res
	if not _preparar_dir(OUT) or not _preparar_dir(OUT + "/glb") or not _preparar_dir(OUT + "/tex"):
		print("ANIMA_BAKE_ERRO não consegui criar " + OUT)
		quit(1)
		return
	var packed: PackedScene = load(_root_res)
	if packed == null:
		print("ANIMA_BAKE_ERRO não carregou " + _root_res)
		quit(1)
		return
	var cena = packed.instantiate()
	if cena == null:
		print("ANIMA_BAKE_ERRO não instanciou " + _root_res)
		quit(1)
		return
	root.add_child(cena)
	for k in 10:
		await process_frame
	await physics_frame
	await physics_frame
	if cena is Node3D:
		_processar(cena, -1, true)
	else:
		_ui_ignored += 1
		for ch in cena.get_children():
			_processar(ch, -1, false)
	var out := {
		"scene": _root_res,
		"scene_name": str(cena.name),
		"nodes": _nodes,
		"materials": _material_list,
		"warnings": _warnings,
		"ui_ignored": _ui_ignored,
		"non3d_ignored": _non3d_ignored,
	}
	var f := FileAccess.open(ProjectSettings.globalize_path(OUT + "/out.json"), FileAccess.WRITE)
	if f == null:
		print("ANIMA_BAKE_ERRO não consegui gravar out.json")
		quit(1)
		return
	f.store_string(JSON.stringify(out))
	f.close()
	print("ANIMA_BAKE_OK nodes=%d materials=%d warnings=%d" % [_nodes.size(), _material_list.size(), _warnings.size()])
	quit(0)
