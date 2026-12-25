#!/usr/bin/env bash
# Piloto real Lady of Steel <-> Anima: importa uma CÓPIA temporária do projeto
# Godot para os formatos do motor, edita a cena main, cria a cena de bolso
# estática, aplica edições, gera preview PNG, exporta para uma pasta Godot NOVA
# e valida tudo no Godot headless — sempre em temp sob ${TMPDIR%/}/opencode.
#
# Uso:
#   techne/scripts/piloto-lady-of-steel.sh
# Variáveis opcionais:
#   LOS_GODOT=/caminho/godot       (padrão: ~/Documents/Lady of Steel/godot)
#   GODOT=/caminho/Godot           (padrão: /Applications/Godot_mono.app/Contents/MacOS/Godot)
#   PILOTO_MANTER=1                (mantém o temp para inspeção; padrão apaga)
#
# O projeto Godot original NUNCA é escrito nem executado: só é lido para hash e
# copiado (sem .godot/.git). O addon godot_mcp é removido apenas da cópia temp.

set -euo pipefail

TECHNE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
LOS_GODOT="${LOS_GODOT:-$HOME/Documents/Lady of Steel/godot}"
GODOT="${GODOT:-/Applications/Godot_mono.app/Contents/MacOS/Godot}"

# Toolchain Rust preparada fora do PATH padrão (se disponível).
if [[ -f "${TMPDIR%/}/opencode/final-rust-path.txt" ]]; then
  WORK="$(cat "${TMPDIR%/}/opencode/final-rust-path.txt")"
  export RUSTUP_HOME="$WORK/rustup"
  export CARGO_HOME="$WORK/cargo"
  export PATH="$WORK/cargo/bin:$PATH"
fi

falhar() {
  echo "ERRO: $*" >&2
  exit 1
}

command -v cargo >/dev/null 2>&1 || falhar "cargo não encontrado (veja ${TMPDIR%/}/opencode/final-rust-path.txt)"
[[ -d "$LOS_GODOT" && -f "$LOS_GODOT/project.godot" ]] || falhar "projeto Godot não encontrado em: $LOS_GODOT"
[[ -x "$GODOT" ]] || falhar "Godot não encontrado/executável em: $GODOT (defina GODOT=...)"

if command -v shasum >/dev/null 2>&1; then
  HASH_CMD=(shasum -a 256)
elif command -v sha256sum >/dev/null 2>&1; then
  HASH_CMD=(sha256sum)
else
  falhar "nem shasum nem sha256sum disponíveis para os hashes SHA-256"
fi

TEMP_BASE="${TMPDIR%/}/opencode"
mkdir -p "$TEMP_BASE"
TMP="$(mktemp -d "$TEMP_BASE/piloto-lady-XXXXXX")"
case "$TMP" in
  "$TEMP_BASE"/piloto-lady-*) ;;
  *) falhar "temp inesperado: $TMP" ;;
esac

limpar() {
  local codigo=$?
  if [[ "${PILOTO_MANTER:-0}" == "1" ]]; then
    echo "temp mantido para inspeção (PILOTO_MANTER=1): $TMP"
  else
    case "$TMP" in
      "$TEMP_BASE"/piloto-lady-*) rm -rf -- "$TMP" ;;
      *) echo "AVISO: limpeza recusada para $TMP" >&2 ;;
    esac
  fi
  return "$codigo"
}
trap limpar EXIT

mkdir -p "$TMP/logs"
echo "temp do piloto: $TMP"
echo "origem Godot: $LOS_GODOT"
echo "Godot: $GODOT ($("$GODOT" --version 2>/dev/null | head -n 1 || true))"

# ── 1. Hashes SHA-256 do original ANTES de qualquer operação ──────────────
hash_origem() {
  (
    cd "$LOS_GODOT"
    find . \( -path './.godot' -o -path './.git' \) -prune -o \
      -type f \( -name 'project.godot' -o -name '*.tscn' -o -name '*.gd' \
        -o -name '*.gdshader' -o -name '*.res' -o -name '*.glb' \
        -o -name '*.gltf' -o -name '*.bin' \) -print0 \
      | LC_ALL=C sort -z | xargs -0 "${HASH_CMD[@]}"
  )
}
sha_de_arquivo() {
  "${HASH_CMD[@]}" "$1" | awk '{print $1}'
}

hash_origem > "$TMP/sha_antes.txt"
N_HASH="$(wc -l < "$TMP/sha_antes.txt" | tr -d ' ')"
[[ "$N_HASH" -gt 100 ]] || falhar "poucos arquivos no manifesto de hash: $N_HASH"
SHA_MANIFESTO_ANTES="$(sha_de_arquivo "$TMP/sha_antes.txt")"
echo "hashes antes: $N_HASH arquivos (manifesto SHA-256 $SHA_MANIFESTO_ANTES)"

# ── cópia temporária sem cache e sem plugin MCP ───────────────────────────
mkdir -p "$TMP/godot_copia"
if command -v rsync >/dev/null 2>&1; then
  rsync -a --exclude='.godot' --exclude='.git' "$LOS_GODOT/" "$TMP/godot_copia/"
else
  cp -R "$LOS_GODOT/." "$TMP/godot_copia/"
  rm -rf -- "$TMP/godot_copia/.godot" "$TMP/godot_copia/.git"
fi
[[ ! -e "$TMP/godot_copia/.godot" ]] || falhar ".godot entrou na cópia temp"

# Remove [editor_plugins] (godot_mcp) só da cópia temp: evita abrir a porta 9080.
awk '
  /^\[editor_plugins\][[:space:]]*$/ { pular = 1; next }
  /^\[/ { pular = 0 }
  pular != 1 { print }
' "$TMP/godot_copia/project.godot" > "$TMP/godot_copia/project.godot.tmp"
mv "$TMP/godot_copia/project.godot.tmp" "$TMP/godot_copia/project.godot"
if grep -q '^\[editor_plugins\]' "$TMP/godot_copia/project.godot"; then
  falhar "não consegui remover [editor_plugins] da cópia temp"
fi
echo "cópia temp pronta (sem .godot; [editor_plugins] removido só na cópia)"

cd "$TECHNE"

# ── 2. Importar Godot -> Anima ────────────────────────────────────────────
t0=$SECONDS
cargo run -q -p godot_ponte --bin godot-ponte -- importar \
  "$TMP/godot_copia" "$TMP/anima" | tee "$TMP/logs/importacao.txt"
DUR_IMPORT=$((SECONDS - t0))
grep -Fq "9 cena(s)" "$TMP/logs/importacao.txt" || falhar "importação não relatou 9 cenas"
grep -Fq "1584 asset(s) copiado(s)" "$TMP/logs/importacao.txt" || falhar "importação não relatou 1584 assets"
grep -Fq "28 recurso(s) opaco(s)" "$TMP/logs/importacao.txt" || falhar "importação não relatou 28 .res opacos"

# ── 3/4/5. Ler/editar com o motor, criar cena de bolso e preview PNG ──────
t0=$SECONDS
cargo run -q -p motor --example piloto_lady -- \
  "$TMP/anima" "$TMP/preview.png" | tee "$TMP/logs/motor_piloto.txt"
DUR_MOTOR=$((SECONDS - t0))
grep -q '^PILOTO_OK$' "$TMP/logs/motor_piloto.txt" || falhar "exemplo do motor não terminou em PILOTO_OK"
[[ -s "$TMP/preview.png" ]] || falhar "preview PNG ausente/vazio"
PREVIEW_BYTES="$(wc -c < "$TMP/preview.png" | tr -d ' ')"

# ── 6. Exportar Anima -> pasta Godot NOVA ─────────────────────────────────
t0=$SECONDS
cargo run -q -p godot_ponte --bin godot-ponte -- exportar \
  "$TMP/anima" "$TMP/godot_export" | tee "$TMP/logs/exportacao.txt"
DUR_EXPORT=$((SECONDS - t0))
grep -Fq "10 cena(s), 15 nó(s), 1 material(is), 1584 asset(s) copiado(s), 28 recurso(s) opaco(s)" \
  "$TMP/logs/exportacao.txt" || falhar "exportação com contagens inesperadas"

# ── 7. Comparar .tscn/.tres exportados com o esperado (grep) ──────────────
PILOTO_TSCN="$TMP/godot_export/piloto_bolso.tscn"
MAT_TRES="$TMP/godot_export/materiais/piloto_chao.tres"
MAIN_TSCN="$TMP/godot_export/main.tscn"
VALIDACAO_TEXTO="$TMP/logs/validacao_texto.txt"
: > "$VALIDACAO_TEXTO"

exigir_contem() {
  local arquivo="$1"
  local texto="$2"
  if grep -Fq -- "$texto" "$arquivo"; then
    printf 'ok   %s :: %s\n' "${arquivo#"$TMP/"}" "$texto" | tee -a "$VALIDACAO_TEXTO"
  else
    printf 'FALHA %s :: não encontrei %s\n' "${arquivo#"$TMP/"}" "$texto" | tee -a "$VALIDACAO_TEXTO" >&2
    exit 1
  fi
}
exigir_ausente() {
  local arquivo="$1"
  local texto="$2"
  if grep -Fq -- "$texto" "$arquivo"; then
    printf 'FALHA %s :: não deveria conter %s\n' "${arquivo#"$TMP/"}" "$texto" | tee -a "$VALIDACAO_TEXTO" >&2
    exit 1
  fi
  printf 'ok   %s :: ausente: %s\n' "${arquivo#"$TMP/"}" "$texto" | tee -a "$VALIDACAO_TEXTO"
}

for arq in "$PILOTO_TSCN" "$MAT_TRES" "$MAIN_TSCN" "$TMP/godot_export/project.godot"; do
  [[ -f "$arq" ]] || falhar "arquivo exportado ausente: $arq"
done

exigir_contem "$PILOTO_TSCN" '[ext_resource type="Material" path="res://materiais/piloto_chao.tres"'
exigir_contem "$PILOTO_TSCN" '[ext_resource type="PackedScene" path="res://assets/themyscira_ferradura/casas/casa_comum.glb"'
exigir_contem "$PILOTO_TSCN" '[ext_resource type="PackedScene" path="res://assets/themyscira_ferradura/estacoes/portal_pilar.glb"'
exigir_contem "$PILOTO_TSCN" '[sub_resource type="PlaneMesh"'
exigir_contem "$PILOTO_TSCN" 'size = Vector2(40.0, 40.0)'
exigir_contem "$PILOTO_TSCN" '[node name="PilotoFerradura" type="Node3D"]'
exigir_contem "$PILOTO_TSCN" '[node name="Chao" type="MeshInstance3D" parent="."]'
exigir_contem "$PILOTO_TSCN" 'material_override = ExtResource('
exigir_contem "$PILOTO_TSCN" '[node name="Casa" parent="." instance=ExtResource('
exigir_contem "$PILOTO_TSCN" 'transform = Transform3D(1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, -9.0, 0.0, -4.0)'
exigir_contem "$PILOTO_TSCN" '[node name="Portal" parent="." instance=ExtResource('
exigir_contem "$PILOTO_TSCN" ', 2.5, 0.0, -3.0)'
exigir_contem "$PILOTO_TSCN" 'fov = 60.0'
exigir_contem "$PILOTO_TSCN" 'near = 0.2'
exigir_contem "$PILOTO_TSCN" 'far = 800.0'
exigir_contem "$PILOTO_TSCN" 'current = true'
exigir_contem "$PILOTO_TSCN" 'light_color = Color(0.8, 0.9, 1.0, 1.0)'
exigir_contem "$PILOTO_TSCN" 'light_energy = 2.2'

exigir_contem "$MAT_TRES" '[gd_resource type="StandardMaterial3D"'
exigir_contem "$MAT_TRES" '[ext_resource type="Texture2D" path="res://assets/cidades-gregas/texturas/terra_alb.jpg"'
exigir_contem "$MAT_TRES" 'albedo_texture = ExtResource('
exigir_contem "$MAT_TRES" 'albedo_color = Color(0.42, 0.56, 0.3, 1.0)'
exigir_contem "$MAT_TRES" 'metallic = 0.3'
exigir_contem "$MAT_TRES" 'roughness = 0.38'
exigir_contem "$MAT_TRES" 'emission_enabled = true'
exigir_contem "$MAT_TRES" 'emission = Color(0.06, 0.04, 0.02, 1.0)'

exigir_contem "$MAIN_TSCN" '[ext_resource type="Script" path="res://main.gd"'
exigir_contem "$MAIN_TSCN" '[node name="MainPiloto" type="Node3D"]'
exigir_contem "$MAIN_TSCN" '1.5, 0.25, -2.0)'
exigir_contem "$TMP/godot_export/project.godot" 'run/main_scene="res://main.tscn"'
exigir_contem "$TMP/godot_export/project.godot" 'config/name="Lady of Steel — Godot"'
exigir_contem "$TMP/godot_export/project.godot" '3d/default_gravity=9.8'
exigir_ausente "$TMP/godot_export/project.godot" '[editor_plugins]'

"${HASH_CMD[@]}" "$PILOTO_TSCN" "$MAT_TRES" "$MAIN_TSCN" | tee "$TMP/logs/sha_exportados.txt"

# ── 6. Validação no Godot headless (só na pasta temp exportada) ───────────
t0=$SECONDS
if ! "$GODOT" --headless --path "$TMP/godot_export" --import > "$TMP/logs/godot_import.log" 2>&1; then
  tail -80 "$TMP/logs/godot_import.log" >&2
  falhar "Godot --headless --import retornou erro"
fi
DUR_GODOT_IMPORT=$((SECONDS - t0))
if grep -qE '^(ERROR|SCRIPT ERROR)' "$TMP/logs/godot_import.log"; then
  grep -nE '^(ERROR|SCRIPT ERROR)' "$TMP/logs/godot_import.log" >&2
  falhar "Godot --import registrou ERROR no log"
fi
echo "godot --import: rc=0 (${DUR_GODOT_IMPORT}s)"

t0=$SECONDS
if ! "$GODOT" --headless --path "$TMP/godot_export" --quit-after 2 res://piloto_bolso.tscn \
  > "$TMP/logs/godot_cena_piloto.log" 2>&1; then
  cat "$TMP/logs/godot_cena_piloto.log" >&2
  falhar "Godot falhou ao carregar res://piloto_bolso.tscn"
fi
DUR_GODOT_CENA=$((SECONDS - t0))
if grep -qE '(ERROR|SCRIPT ERROR|Parse Error|Failed loading)' "$TMP/logs/godot_cena_piloto.log"; then
  cat "$TMP/logs/godot_cena_piloto.log" >&2
  falhar "carga de piloto_bolso.tscn registrou erro"
fi
echo "godot cena piloto: rc=0 sem erros (${DUR_GODOT_CENA}s)"

# Sonda GDScript temporária DENTRO da pasta exportada temp.
cat > "$TMP/godot_export/probe_piloto.gd" <<'GDSCRIPT'
extends SceneTree

var falhas := 0

func _init() -> void:
	_executar.call_deferred()

func _ok(cond: bool, msg: String) -> void:
	if cond:
		print("  ok   ", msg)
	else:
		falhas += 1
		print("  FALHA ", msg)

func _perto(a: float, b: float, tol := 0.0001) -> bool:
	return absf(a - b) <= tol

func _perto3(v: Vector3, e: Vector3, tol := 0.0001) -> bool:
	return _perto(v.x, e.x, tol) and _perto(v.y, e.y, tol) and _perto(v.z, e.z, tol)

func _malhas_com_mesh(no: Node) -> int:
	var n := 0
	if no is MeshInstance3D and (no as MeshInstance3D).mesh != null:
		n += 1
	for c in no.get_children():
		n += _malhas_com_mesh(c)
	return n

func _executar() -> void:
	var ps: PackedScene = load("res://piloto_bolso.tscn")
	_ok(ps != null, "piloto_bolso.tscn carrega como PackedScene")
	if ps == null:
		print("PROBE_FALHOU")
		quit(1)
		return
	var cena: Node3D = ps.instantiate()
	_ok(cena.name == "PilotoFerradura" and cena.get_class() == "Node3D", "raiz PilotoFerradura/Node3D")
	_ok(cena.get_child_count() == 5, "5 filhos na raiz")
	_ok(cena.get_node_or_null("Chao") is MeshInstance3D, "Chao é MeshInstance3D")
	_ok(cena.get_node_or_null("Casa") != null, "Casa instanciada")
	_ok(cena.get_node_or_null("Portal") != null, "Portal instanciado")
	_ok(cena.get_node_or_null("Camera") is Camera3D, "Camera é Camera3D")
	_ok(cena.get_node_or_null("Sol") is DirectionalLight3D, "Sol é DirectionalLight3D")

	var chao: MeshInstance3D = cena.get_node("Chao")
	_ok(chao.mesh is PlaneMesh, "Chao.mesh é PlaneMesh")
	if chao.mesh is PlaneMesh:
		var tam: Vector2 = (chao.mesh as PlaneMesh).size
		_ok(_perto(tam.x, 40.0) and _perto(tam.y, 40.0), "PlaneMesh.size=Vector2(40,40)")
	var mat = chao.material_override
	_ok(mat is StandardMaterial3D, "material_override é StandardMaterial3D")
	if mat is StandardMaterial3D:
		var m := mat as StandardMaterial3D
		_ok(_perto(m.albedo_color.r, 0.42) and _perto(m.albedo_color.g, 0.56) and _perto(m.albedo_color.b, 0.30) and _perto(m.albedo_color.a, 1.0), "material albedo=(0.42,0.56,0.30,1.0)")
		_ok(_perto(m.metallic, 0.30), "material metallic=0.30")
		_ok(_perto(m.roughness, 0.38), "material roughness=0.38")
		_ok(_perto(m.emission.r, 0.06) and _perto(m.emission.g, 0.04) and _perto(m.emission.b, 0.02) and m.emission_enabled, "material emission=(0.06,0.04,0.02) ligado")
		_ok(m.albedo_texture is Texture2D, "material tem textura real")
		if m.albedo_texture != null:
			var ptex := m.albedo_texture.resource_path
			_ok(ptex.ends_with("assets/cidades-gregas/texturas/terra_alb.jpg"), "textura = terra_alb.jpg (%s)" % ptex)

	var casa: Node3D = cena.get_node("Casa")
	var portal: Node3D = cena.get_node("Portal")
	_ok(_malhas_com_mesh(casa) > 0, "GLB Casa traz MeshInstance3D com malha (%d)" % _malhas_com_mesh(casa))
	_ok(_malhas_com_mesh(portal) > 0, "GLB Portal traz MeshInstance3D com malha (%d)" % _malhas_com_mesh(portal))
	_ok(_perto3(casa.transform.origin, Vector3(-9.0, 0.0, -4.0)), "Casa origem=(-9,0,-4)")
	_ok(_perto3(portal.transform.origin, Vector3(2.5, 0.0, -3.0)), "Portal origem=(2.5,0,-3) (editado)")
	var esc := portal.transform.basis.get_scale()
	_ok(_perto(esc.x, 1.8) and _perto(esc.y, 1.2) and _perto(esc.z, 1.8), "Portal escala=(1.8,1.2,1.8) (editado)")
	var euler := portal.transform.basis.orthonormalized().get_euler()
	_ok(absf(euler.y - deg_to_rad(30.0)) <= 0.001, "Portal rotação Y=30° (%.5f rad, editado)" % euler.y)

	var cam: Camera3D = cena.get_node("Camera")
	_ok(_perto(cam.fov, 60.0) and _perto(cam.near, 0.2) and _perto(cam.far, 800.0) and cam.current, "Camera fov=60 near=0.2 far=800 current=true (editada)")
	_ok(_perto3(cam.transform.origin, Vector3(0.0, 4.0, 15.0)), "Camera origem=(0,4,15)")

	var sol: DirectionalLight3D = cena.get_node("Sol")
	_ok(_perto(sol.light_color.r, 0.8) and _perto(sol.light_color.g, 0.9) and _perto(sol.light_color.b, 1.0) and _perto(sol.light_energy, 2.2), "Sol cor=(0.8,0.9,1.0) energia=2.2 (editado)")
	_ok(_perto3(sol.transform.origin, Vector3(0.0, 8.0, 0.0)), "Sol origem=(0,8,0)")

	var main_ps: PackedScene = load("res://main.tscn")
	_ok(main_ps != null, "main.tscn carrega")
	if main_ps != null:
		var main: Node3D = main_ps.instantiate()
		_ok(main.name == "MainPiloto" and main.get_class() == "Node3D", "main raiz renomeada MainPiloto/Node3D")
		_ok(_perto3(main.transform.origin, Vector3(1.5, 0.25, -2.0)), "main origem=(1.5,0.25,-2.0) (editada)")
		var em := main.transform.basis.orthonormalized().get_euler()
		_ok(absf(em.y - deg_to_rad(20.0)) <= 0.001, "main rotação Y=20° (%.5f rad)" % em.y)
		_ok(main.get_script() != null, "main mantém script")
		main.free()

	cena.free()
	await process_frame
	print("PROBE_", "OK" if falhas == 0 else "FALHOU")
	quit(0 if falhas == 0 else 1)
GDSCRIPT

if ! "$GODOT" --headless --path "$TMP/godot_export" -s res://probe_piloto.gd \
  > "$TMP/logs/godot_probe.log" 2>&1; then
  cat "$TMP/logs/godot_probe.log" >&2
  falhar "sonda GDScript do piloto falhou"
fi
grep -q '^PROBE_OK$' "$TMP/logs/godot_probe.log" || { cat "$TMP/logs/godot_probe.log" >&2; falhar "sonda não imprimiu PROBE_OK"; }
if grep -qE '^(ERROR|SCRIPT ERROR|PROBE_FALHOU)|FALHA' "$TMP/logs/godot_probe.log"; then
  cat "$TMP/logs/godot_probe.log" >&2
  falhar "sonda registrou erro/falha"
fi
echo "godot sonda: $(grep -c '^  ok' "$TMP/logs/godot_probe.log") verificações ok, PROBE_OK"

# Teste de fumaça do próprio jogo exportado (prova que o projeto não quebrou).
t0=$SECONDS
if ! "$GODOT" --headless --path "$TMP/godot_export" -s res://scenes/themyscira/testes/teste_core.gd \
  > "$TMP/logs/godot_teste_core.log" 2>&1; then
  tail -80 "$TMP/logs/godot_teste_core.log" >&2
  falhar "teste_core.gd falhou no projeto exportado"
fi
DUR_GODOT_CORE=$((SECONDS - t0))
grep -Fq 'CORE OK — 42 verificações' "$TMP/logs/godot_teste_core.log" || { tail -80 "$TMP/logs/godot_teste_core.log" >&2; falhar "teste_core sem CORE OK — 42 verificações"; }
grep -Fq '13 casas (13 kit, 0 fallback)' "$TMP/logs/godot_teste_core.log" || { tail -80 "$TMP/logs/godot_teste_core.log" >&2; falhar "teste_core sem 13 casas (13 kit, 0 fallback)"; }
grep -Fq '"EstacoesC05: ok", "Vegetacao: ok", "Natureza: ok", "Atmosfera: ok", "TexturasPBR: ok"' "$TMP/logs/godot_teste_core.log" || { tail -80 "$TMP/logs/godot_teste_core.log" >&2; falhar "teste_core sem os 5 módulos ok"; }
if grep -qE '^(ERROR|SCRIPT ERROR)' "$TMP/logs/godot_teste_core.log"; then
  grep -nE '^(ERROR|SCRIPT ERROR)' "$TMP/logs/godot_teste_core.log" >&2
  falhar "teste_core registrou ERROR"
fi
echo "godot teste_core no exportado: rc=0, CORE OK — 42 verificações, 13 casas, 5 módulos ok (${DUR_GODOT_CORE}s)"

# ── 1 (depois). Original byte a byte inalterado ───────────────────────────
hash_origem > "$TMP/sha_depois.txt"
SHA_MANIFESTO_DEPOIS="$(sha_de_arquivo "$TMP/sha_depois.txt")"
if ! cmp -s "$TMP/sha_antes.txt" "$TMP/sha_depois.txt"; then
  diff -u "$TMP/sha_antes.txt" "$TMP/sha_depois.txt" >&2 || true
  falhar "o projeto Godot original mudou durante o piloto!"
fi
echo "ORIGEM_INTACTA: $N_HASH hashes SHA-256 idênticos antes/depois (manifesto $SHA_MANIFESTO_ANTES / $SHA_MANIFESTO_DEPOIS)"

# ── resumo ────────────────────────────────────────────────────────────────
echo "RESUMO: import=${DUR_IMPORT}s motor+preview=${DUR_MOTOR}s export=${DUR_EXPORT}s godot_import=${DUR_GODOT_IMPORT}s preview=${PREVIEW_BYTES}B"
echo "logs/artefatos em: $TMP/logs"
echo "PILOTO_COMPLETO"
