// Port of KiCad 10.0.8 qa/tests/spice/test_library_spice.cpp.

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::sim::Reporter;
use crate::sim::library::SimLibrary;
use crate::sim::model::{Category, SimModel};
use crate::sim::types::Type;
use crate::sim::value::ValueType;

fn load_library(base_name: &str) -> Vec<(String, Arc<SimModel>)> {
    let reference = std::env::var("KELVIN_REF").expect("KELVIN_REF names the reference directory");
    let path = format!("{reference}/kicad/qa/data/eeschema/spice_netlists/libraries/{base_name}.lib.spice");
    let library = SimLibrary::create(&path, &mut Reporter::default(), &mut |lib_path, _, _| lib_path.to_string()).unwrap();
    library.model_names.iter().zip(&library.models).filter_map(|(name, model)| model.clone().map(|m| (name.clone(), m))).collect()
}

fn param<'m>(model: &'m SimModel, name: &str) -> &'m str {
    &model.find_param(name).unwrap_or_else(|| panic!("no param {name}")).value
}

fn check_params(model: &SimModel, name: &str, expected_name: &str, params: &[(&str, &str)]) {
    assert_eq!(model.get_type(), Type::D);
    assert_eq!(name, expected_name);
    for (param_name, value) in params {
        assert_eq!(param(model, param_name), *value, "{expected_name} {param_name}");
    }
}

fn compare_to_usual_diode_model(model: &SimModel, name: &str, index: usize) {
    assert_eq!(model.get_type(), Type::D);
    assert_eq!(name, format!("{}{index}_Usual", model.get_spice_info().model_type.to_uppercase()));
    for (param_name, value) in [("bv", "1.1u"), ("cjo", "2.2m"), ("ibv", "3.3"), ("is", "4.4k"), ("m_", "5.5M"), ("n", "6.6G")] {
        assert_eq!(param(model, param_name), value, "{name} {param_name}");
    }
}

fn compare_to_empty_model(model: &SimModel, name: &str, index: usize) {
    assert_eq!(name, format!("{}{index}_Empty", model.get_spice_info().model_type.to_uppercase()));
    for i in 0..model.get_param_count() {
        assert_eq!(model.get_param_override(i).value, "", "{name} {}", model.get_param(i).info.name);
    }
}

fn test_transistor(model: &SimModel, name: &str, mut index: usize, model_type: Type, param_names: &str) {
    if model.get_type() != model_type {
        index += 1;
    }
    assert_eq!(model.get_type(), model_type, "{name}");
    let mut spice_model_type = model.get_spice_info().model_type;
    let mut field_value = model.get_type_info().field_value;
    if spice_model_type == "VDMOS NCHAN" {
        spice_model_type = "NMOS";
        field_value = "VD";
    }
    if spice_model_type == "VDMOS PCHAN" {
        spice_model_type = "PMOS";
        field_value = "VD";
    }
    assert_eq!(name, format!("_{index}_{spice_model_type}_{field_value}"));
    for (i, param_name) in param_names.split_whitespace().enumerate() {
        let param = model.find_param(param_name).unwrap_or_else(|| panic!("{name}: no param {param_name}"));
        let context = format!("{name} {param_name}");
        if i % 10 == 0 {
            assert!(param.value == "0M" || param.value == "0", "{context}: {}", param.value);
        } else if param.info.value_type == ValueType::Int {
            assert_eq!(param.value, format!("{}", i % 10), "{context}");
        } else if param.info.category == Category::Flags {
            assert_eq!(param.value, "", "{context}");
        } else {
            assert_eq!(param.value, format!("{0}000.0{0}M", i % 10), "{context}");
        }
    }
}

#[test]
fn subckts() {
    let models = load_library("subckts");
    assert_eq!(models.len(), 7);
    let names = ["NO_PARAMS_0", "ONE_PARAM_1", "ONE_PARAM_SHORT_FORM_2", "two_params_3", "two_params_short_form_4", "NOTHING_5", "Numparam_inside_6"];
    let params: [&[(&str, &str)]; 7] = [
        &[],
        &[("PARAM1", "1")],
        &[("PARAM1", "1.0")],
        &[("param1", "1.1e+1"), ("param2", "2.2e+2")],
        &[("param1", "1.1E+1"), ("param2", "2.2E+2")],
        &[],
        &[],
    ];
    for (i, (name, model)) in models.iter().enumerate() {
        assert_eq!(model.get_type(), Type::Subckt);
        assert_eq!(name, names[i]);
        if i == 0 {
            continue;
        }
        assert_eq!(model.get_param_count(), params[i].len(), "{name}");
        for (k, (param_name, default)) in params[i].iter().enumerate() {
            assert_eq!(model.get_param(k).info.name, *param_name);
            assert_eq!(model.get_param(k).info.default_value, *default);
        }
        match i {
            2 => {}
            5 => assert_eq!(model.get_pin_count(), 0),
            _ => assert_eq!(model.get_pin_count(), 2, "{name}"),
        }
        if i < 5 {
            assert_eq!(model.get_pin(0).model_pin_name, "1");
            assert_eq!(model.get_pin(1).model_pin_name, "2");
        }
    }
}

#[test]
fn diodes() {
    let models = load_library("diodes");
    assert_eq!(models.len(), 26);
    for (i, (name, model)) in models.iter().enumerate() {
        match i {
            0 => check_params(model, name, "1N4148", &[
                ("bv", "100"), ("cjo", "4p"), ("ibv", "100u"), ("is", "4n"), ("m_", "0.33"), ("n", "2"), ("rs", "0.5"),
                ("tt", "10n"), ("vj", "0.8"),
            ]),
            1 => check_params(model, name, "D1", &[
                ("is", "1.23n"), ("n", "1.23"), ("rs", ".7890"), ("ikf", "12.34m"), ("xti", "3"), ("eg", "1.23"),
                ("cjo", "0.9p"), ("m_", ".56"), ("vj", ".78"), ("fc", ".9"), ("isr", "12.34n"), ("nr", "2.345"),
                ("bv", "100"), ("ibv", "100u"), ("tt", "12.34n"),
            ]),
            2 | 3 | 10..=17 | 19..=21 => compare_to_usual_diode_model(model, name, i),
            4 => check_params(model, name, "D4", &[
                ("is", "0.1p"), ("rs", "2"), ("cjo", "3p"), ("tt", "45n"), ("bv", "678"), ("ibv", "0.1p"),
            ]),
            5..=9 => compare_to_empty_model(model, name, i),
            18 => check_params(model, name, "D<>/?:\\|[]!@#$%^&-_18", &[
                ("n", "-1.1"), ("m_", "2.2"), ("is", "-3.3m"), ("ibv", "44k"), ("cjo", "55u"), ("bv", "6.6M"),
            ]),
            22 => check_params(model, name, "D22", &[
                ("is", "11.1n"), ("n", "2.2"), ("rs", "33.3m"), ("ikf", "99.9"), ("xti", "3"), ("eg", "1.1"),
            ]),
            23 => check_params(model, name, "D23", &[
                ("is", "11.1n"), ("n", "2.2"), ("rs", "33.3m"), ("ikf", "111.1"), ("xti", "3"), ("eg", "2.2"), ("m_", ".3"),
            ]),
            24 => check_params(model, name, "D24", &[
                ("is", "11.1n"), ("n", "1.1"), ("rs", "33.3m"), ("ikf", "99.9"), ("xti", "3"), ("eg", "1.1"),
            ]),
            25 => check_params(model, name, "D25", &[
                ("is", "0M"), ("jsw", "1000.01M"), ("tnom", "2000.02M"), ("rs", "3000.03M"), ("trs", "4000.04M"),
                ("trs2", "5000.05M"), ("n", "6000.06M"), ("ns", "7000.07M"), ("tt", "8000.08M"), ("ttt1", "9000.09M"),
                ("ttt2", "0M"), ("cjo", "1000.01M"), ("vj", "2000.02M"), ("m_", "3000.03M"), ("tm1", "4000.04M"),
                ("tm2", "5000.05M"), ("cjp", "6000.06M"), ("php", "7000.07M"), ("mjsw", "8000.08M"), ("ikf", "9000.09M"),
                ("ikr", "0M"), ("nbv", "1000.01M"), ("area_", "2000.02M"), ("pj_", "3000.03M"), ("tlev", "4"), ("tlevc", "5"),
                ("eg", "6000.06M"), ("xti", "7000.07M"), ("cta", "8000.08M"), ("ctp", "9000.09M"), ("tpb", "0M"),
                ("tphp", "1000.01M"), ("jtun", "2000.02M"), ("jtunsw", "3000.03M"), ("ntun", "4000.04M"),
                ("xtitun", "5000.05M"), ("keg", "6000.06M"), ("kf", "7000.07M"), ("af", "8000.08M"), ("fc", "9000.09M"),
                ("fcs", "0M"), ("bv", "1000.01M"), ("ibv", "2000.02M"), ("tcv", "3000.03M"), ("cond", "4000.04M"),
                ("isr", "5000.05M"), ("nr", "6000.06M"), ("fv_max", "7000.07M"), ("bv_max", "8000.08M"),
                ("id_max", "9000.09M"), ("te_max", "0M"), ("pd_max", "1000.01M"), ("rth0", "2000.02M"), ("cth0", "3000.03M"),
                ("lm_", "4000.04M"), ("lp_", "5000.05M"), ("wm_", "6000.06M"), ("wp_", "7000.07M"), ("xom", "8000.08M"),
                ("xoi", "9000.09M"), ("xm", "0M"), ("xp", "1000.01M"),
            ]),
            _ => panic!("unknown model index {i}"),
        }
    }
}

const VBIC: &str = "rcx rci vo gamm hrcf rbx rbi re rs rbp is_ nf nr fc cbeo cje pe me aje cbco cjc qco cjep pc mc ajc cjcp ps ms \
    ajs ibei wbe nei iben nen ibci nci ibcn ncn avc1 avc2 isp wsp nfp ibeip ibenp ibcip ncip ibcnp ncnp vef ver ikf ikr ikp tf qtf xtf \
    vtf itf tr td kfn afn bfn xre xrb xrbi xrc xrci xrs xvo ea eaie eaic eais eane eanc eans xis xii xin tnf tavc rth cth vrt art ccso \
    qbm nkf xikf xrcx xrbx xrbp isrr xisr dear eap vbbe nbbe ibbe tvbbe1 tvbbe2 tnbbe ebbe dtemp_ vers vref vbe_max vbc_max vce_max";

const GUMMELPOON: &str = "is_ nf ise ne bf ikf vaf nr isc nc br ikr var rb irb rbm re rc xtb eg xti cje vje mje tf xtf vtf itf ptf \
    cjc vjc mjc xcjc tr cjs vjs mjs fc";

const HICUM2: &str = "c10 qp0 ich hf0 hfe hfc hjei ahjei rhjei hjci ibeis mbei ireis mrei ibeps mbep ireps mrep mcf tbhrec ibcis \
    mbci ibcxs mbcx ibets abet tunode favl qavl kavl alfav alqav alkav rbi0 rbx fgeo fdqr0 fcrbi fqi re rcx itss msf iscs msc tsf rsu \
    csu cjei0 vdei zei ajei cjep0 vdep zep ajep cjci0 vdci zci vptci cjcx0 vdcx zcx vptcx fbcpar fbepar cjs0 vds zs vpts cscp0 vdsp \
    zsp vptsp t0 dt0h tbvl tef0 gtfe thcs ahc fthc rci0 vlim vces vpt aick delck tr vcbar icbar acbar cbepar cbcpar alqf alit flnqs kf \
    af cfbe flcono kfre afre latb latl vgb alt0 kt0 zetaci alvs alces zetarbi zetarbx zetarcx zetare zetacx vge vgc vgs f1vg f2vg \
    zetact zetabet alb dvgbe zetahjei zetavgbe flsh rth zetarth alrth cth flcomp vbe_max vbc_max vce_max";

#[test]
fn bjts() {
    let models = load_library("bjts");
    assert_eq!(models.len(), 8);
    for (i, (name, model)) in models.iter().enumerate() {
        let (model_type, params) = match i {
            0 => (Type::NpnVbic, VBIC),
            1 => (Type::PnpVbic, VBIC),
            2 => (Type::NpnGummelpoon, GUMMELPOON),
            3 => (Type::PnpGummelpoon, GUMMELPOON),
            4 => (Type::NpnHicum2, HICUM2),
            5 => (Type::PnpHicum2, HICUM2),
            _ => (Type::NpnGummelpoon, "is_ nf ise ne bf ikf vaf nr isc nc"),
        };
        test_transistor(model, name, i, model_type, params);
    }
}

const VDMOS: &str = "vto kp phi lambda theta rd_ rs_ rg tnom kf af rq vq mtriode tcvth mu texp0 texp1 trd1 trd2 trg1 trg2 trs1 \
    trs2 trb1 trb2 subshift ksubthres tksubthres1 tksubthres2 bv ibv nbv rds rb n tt eg xti is_ vj cjo m_ fc cgdmin cgdmax a cgs_ \
    rthjc rthca cthj vgs_max vgd_max vds_max vgsr_max vgdr_max pd_max id_max idr_max te_max rth_ext derating";

#[test]
fn fets() {
    let models = load_library("fets");
    assert_eq!(models.len(), 46);
    let cases: [(Type, &str); 46] = [
        (Type::NjfetShichmanhodges, "vt0 beta lambda rd rs cgs cgd pb is_ fc"),
        (Type::PjfetShichmanhodges, "vt0 beta lambda rd rs cgs cgd pb is_ fc"),
        (Type::NjfetParkerskellern, "vbi af beta cds cgd cgs delta hfeta mvst mxi"),
        (Type::PjfetParkerskellern, "vbi af beta cds cgd cgs delta hfeta mvst mxi"),
        (Type::NmesStatz, "vt0 alpha beta lambda b rd rs cgs cgd_ pb"),
        (Type::PmesStatz, "vt0 alpha beta lambda b rd rs cgs cgd_ pb"),
        (Type::NmesYtterdal, "vto lambda lambdahf beta vs rd rs rg ri rf"),
        (Type::PmesYtterdal, "vto lambda lambdahf beta vs rd rs rg ri rf"),
        (Type::NmesHfet1, "vt0 lambda rd rs rg rdi rsi rgs rgd eta"),
        (Type::PmesHfet1, "vt0 lambda rd rs rg rdi rsi rgs rgd eta"),
        (Type::NmesHfet2, "vs ggr js del delta deltad di epsi eta eta1"),
        (Type::PmesHfet2, "vs ggr js del delta deltad di epsi eta eta1"),
        (Type::NmosVdmos, VDMOS),
        (Type::PmosVdmos, VDMOS),
        (Type::NmosMos1, "vto kp gamma phi lambda rd_ rs_ cbd_ cbs_ is_"),
        (Type::PmosMos1, "vto kp gamma phi lambda rd_ rs_ cbd_ cbs_ is_"),
        (Type::NmosMos2, "vto kp gamma phi lambda rd_ rs_ cbd_ cbs_ is_"),
        (Type::PmosMos2, "vto kp gamma phi lambda rd_ rs_ cbd_ cbs_ is_"),
        (Type::NmosMos3, "vto theta gamma phi eta rd_ rs_ cbd_ cbs_ is_"),
        (Type::PmosMos3, "vto theta gamma phi eta rd_ rs_ cbd_ cbs_ is_"),
        (Type::NmosBsim1, "vfb lvfb wvfb phi lphi wphi k1 lk1 wk1 k2"),
        (Type::PmosBsim1, "vfb lvfb wvfb phi lphi wphi k1 lk1 wk1 k2"),
        (Type::NmosBsim2, "bib lbib wbib vghigh lvghigh wvghigh waib bi0 lbi0 wbi0"),
        (Type::PmosBsim2, "bib lbib wbib vghigh lvghigh wvghigh waib bi0 lbi0 wbi0"),
        (Type::NmosMos6, "vto nvth gamma phi lambda rd_ rs_ cbd_ cbs_ is_"),
        (Type::PmosMos6, "vto nvth gamma phi lambda rd_ rs_ cbd_ cbs_ is_"),
        (Type::NmosBsim3, "tox toxm cdsc cdscb cdscd cit nfactor xj vsat at"),
        (Type::PmosBsim3, "tox toxm cdsc cdscb cdscd cit nfactor xj vsat at"),
        (Type::NmosMos9, "vto theta gamma phi eta rd_ rs_ cbd_ cbs_ is_"),
        (Type::PmosMos9, "vto theta gamma phi eta rd_ rs_ cbd_ cbs_ is_"),
        (Type::NmosB4soi, "tox toxp toxm dtoxcv cdsc cdscb cdscd cit nfactor vsat"),
        (Type::PmosB4soi, "tox toxp toxm dtoxcv cdsc cdscb cdscd cit nfactor vsat"),
        (Type::NmosBsim4, "rbps0 rbpsl rbpsw rbpsnf rbpd0 rbpdl rbpdw rbpdnf rbpbx0 rbpbxl"),
        (Type::PmosBsim4, "rbps0 rbpsl rbpsw rbpsnf rbpd0 rbpdl rbpdw rbpdnf rbpbx0 rbpbxl"),
        (Type::NmosB3soifd, "tox cdsc cdscb cdscd cit nfactor vsat at a0 ags"),
        (Type::PmosB3soifd, "tox cdsc cdscb cdscd cit nfactor vsat at a0 ags"),
        (Type::NmosB3soidd, "tox cdsc cdscb cdscd cit nfactor vsat at a0 ags"),
        (Type::PmosB3soidd, "tox cdsc cdscb cdscd cit nfactor vsat at a0 ags"),
        (Type::NmosB3soipd, "tox cdsc cdscb cdscd cit nfactor vsat at a0 ags"),
        (Type::PmosB3soipd, "tox cdsc cdscb cdscd cit nfactor vsat at a0 ags"),
        (Type::NmosHisim2, "depmue0 depmue0l depmue0lp depmue1 depmue1l depmue1lp depmueback0 depmueback0l depmueback0lp depmueback1"),
        (Type::PmosHisim2, "depmue0 depmue0l depmue0lp depmue1 depmue1l depmue1lp depmueback0 depmueback0l depmueback0lp depmueback1"),
        (Type::NmosHisimhv1, "prd prd22 prd23 prd24 prdict1 prdov13 prdslp1 prdvb prdvd prdvg11"),
        (Type::PmosHisimhv1, "prd prd22 prd23 prd24 prdict1 prdov13 prdslp1 prdvb prdvd prdvg11"),
        (Type::NmosHisimhv2, "pjs0d pjs0swd pnjd pcisbkd pvdiffjd pjs0s pjs0sws prs prth0 pvover"),
        (Type::PmosHisimhv2, "pjs0d pjs0swd pnjd pcisbkd pvdiffjd pjs0s pjs0sws prs prth0 pvover"),
    ];
    for (i, (name, model)) in models.iter().enumerate() {
        test_transistor(model, name, i, cases[i].0, cases[i].1);
    }
}

#[test]
fn invalid_binary_file() {
    assert_eq!(load_library("invalid_binary").len(), 0);
}

#[test]
fn cpl_models() {
    let mut spice_by_name = BTreeMap::new();
    for (name, model) in load_library("cpl_models") {
        assert_eq!(model.get_type(), Type::Rawspice, "{name}");
        spice_by_name.insert(name, model.spice_code.clone());
    }
    assert_eq!(spice_by_name.len(), 5);
    let code_contains = |name: &str, fragment: &str| {
        let code = spice_by_name.get(name).unwrap_or_else(|| panic!("no model {name}"));
        assert!(code.contains(fragment), "{name}: {code:?} lacks {fragment:?}");
    };
    code_contains("PLINE_MIXED", "R=1 0 1 L={L11} {L12} {L22} G=0 0 0 C={C11} {C12} {C22}");
    code_contains("PLINE_BRACE_FIRST", "R={R11} 0 {R22} L=1e-9 {L12} 1e-9");
    code_contains("PLINE_BRACED", "R={R11} {R12} {R22}");
    code_contains("PLINE_NUMERIC", "R=1 0 1 L=1e-9 0 1e-9");
    code_contains("PLINE_EMPTY", "PLINE_EMPTY CPL");
}
