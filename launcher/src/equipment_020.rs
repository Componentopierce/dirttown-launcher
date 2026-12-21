//! Compatibility for loose, pre-0.2 equipment definitions on Windows Steam build 27535554.
use crate::{
    core::{game_by_exe, game_running, list_mods, plain_dir, sha_bytes, sha_file, Res},
    locked,
};
use std::{fs, io::Write, path::Path};

struct Linkage {
    model: &'static str,
    original: &'static str,
    updated: &'static str,
    tables: &'static str,
}
// Only the new linkage tables. Seat geometry follows each stick's lug,
// masses scale with the chassis. No replacement vehicle models.
const LINKAGES: &[Linkage] = &[
    Linkage {
        model: "350",
        original: "5c6cd76e408a5b277a23e33369c3e4011aca520afab63b398245bd9ad8f9d41f",
        updated: "29ad2f02e1de0a9da77af3e7d4200e8529a4fe61899ea6d667c91d70b7bf7cba",
        tables: r#"pins = [[0.2842, -0.0501], [0.3677, 0.4236]]
bracket_mass = 0
[coupler]
drop = 0.2886
pitch = 0.481
pin_diameter = 0.0553
pin_half_length = 0.1812
mass = 322
curl = 10.0
boxes = [[0.1363, 0.2391, 0.024, 0.0321, 0.3514, 0.1202], [-0.1363, 0.2391, 0.024, 0.0321, 0.3514, 0.1202], [0.0, 0.2405, 0.1443, 0.1683, 0.3687, 0.0321], [0.0, 0.6243, 0.1978, 0.0187, 0.06, 0.0826]]
jaw_x = [0.0641, 0.1363]
jaws = [
  [0.3086, 0.2076, 0.3006, 0.0473, 0.0],
  [-0.0148, 0.2139, 0.0413, 0.024, 29.1],
  [0.2052, 0.3126, 0.1715, 0.0561, 0.0],
  [0.398, 0.2961, 0.024, 0.0707, 37.4],
  [-0.0233, 0.3455, 0.0569, 0.0233, 0.0],
  [0.2525, 0.3848, 0.0922, 0.016, 0.0],
  [0.5619, 0.3006, 0.0473, 0.0441, 0.0],
  [0.5419, 0.3663, 0.016, 0.0309, -24.6],
  [0.5811, 0.3748, 0.0281, 0.0301, 0.0],
]
housing = [[0.0761, 0.2665, 0.4028, 0.0521, 0.0541, 0.018], [-0.0761, 0.2665, 0.4028, 0.0521, 0.0541, 0.018], [0.0, 0.5752, 0.3948, 0.0641, 0.0341, 0.01]]
wedge = [0.0561, 0.3647, 0.5731, 0.3223, 0.3848]
wedge_travel = 0.2084
wedge_drawn_travel = 0.1523
wedge_stroke_s = 0.6
lock_reach = 0.2128
assist_s = 0.5
turn_s = 1.0
ask_reach = 4.0
keep_reach = 8.0
[tiltrotator]
mesh = "tiltrotator.mesh"
tilt_at = [0.3194, 0.2405]
rotate_drop = 0.1402
lower_at = [-0.1322, -0.2405]
lower_jaws = [
  [0.3086, 0.2076, 0.3006, 0.0473, 0.0],
  [-0.0148, 0.2139, 0.0413, 0.024, 29.1],
  [0.1531, 0.3126, 0.1195, 0.0561, 0.0],
  [0.3247, 0.2866, 0.0521, 0.0301, 0.0],
  [0.4017, 0.2635, 0.024, 0.0707, 60.0],
  [-0.0233, 0.3455, 0.0569, 0.0233, 0.0],
  [0.5619, 0.3006, 0.0473, 0.0441, 0.0],
  [0.5419, 0.3663, 0.016, 0.0309, -24.6],
  [0.5811, 0.3748, 0.0281, 0.0301, 0.0],
]
lower_housing = [[0.0, 0.5752, 0.3948, 0.0641, 0.0341, 0.01]]
cylinders = [[0.2721, 0.1201, 0.1551, 0.2472, -0.12, 0.1444], [-0.2704, 0.1201, 0.1551, -0.2472, -0.12, 0.1436]]
frame_boxes = [[0.1523, 0.2476, 0.0681, 0.0121, 0.3438, 0.1643], [-0.1523, 0.2476, 0.0681, 0.0121, 0.3438, 0.1643], [0.0, 0.2485, 0.2245, 0.2044, 0.3447, 0.016], [0.1884, 0.1201, 0.1677, 0.0161, 0.1363, 0.0728], [-0.1884, 0.1201, 0.1677, 0.016, 0.1363, 0.0728], [0.0, 0.2204, 0.3401, 0.1789, 0.2846, 0.0996], [0.2708, 0.1202, 0.155, 0.0663, 0.1026, 0.0521], [-0.2699, 0.1202, 0.155, 0.0655, 0.1026, 0.0521]]
tilt_boxes = [[0.0, -0.024, 0.0721, 0.2405, 0.3046, 0.1042]]
rotor_boxes = [[0.0, 0.0, 0.0177, 0.2325, 0.2325, 0.01], [0.0, 0.0091, 0.0708, 0.2081, 0.1614, 0.0321]]
frame_mass = 401
tilt_mass = 321
rotor_mass = 481
inertia_scale = 10
curl_max_deg = 117
tilt_max_deg = 40
hold_torque = 34122
hold_damping = 2
grade_gain = 10
grade_dead = 0.005
grade_least = 0.3
tilt_rate = 0.375
tilt_torque = 68244
rotate_rate = 0.6
rotate_torque = 18192
grip_pin = [0.2084, 0.3527, 0.0681]
grip_closed_deg = 8.0
grip_open_deg = 100.0
grip_rate = 1.5
grip_torque = 13652
switch_reach = 0.7094
grip_mass = [53, 27]
grip_cylinders = [[0.2325, -0.1122, 0.0681, 0.0212, 0.0292, 0.0], [-0.2325, -0.1122, 0.0681, -0.0212, 0.0292, 0.0]]
grip_boxes_l = [[-0.0084, 0.0794, 0.0, 0.0865, 0.043, 0.0401, 128.3], [-0.106, 0.1412, 0.0, 0.0843, 0.0352, 0.0401, 154.9], [-0.2201, 0.1561, 0.0, 0.0791, 0.0289, 0.0401, -178.5], [-0.3268, 0.1208, 0.0, 0.0742, 0.023, 0.0401, -151.9], [-0.3973, 0.0499, 0.0, 0.0616, 0.0209, 0.0401, -125.3], [0.0, 0.0, 0.0, 0.0545, 0.0545, 0.0401, 128.3]]
grip_boxes_r = [[0.0084, 0.0794, 0.0, 0.0865, 0.043, 0.0401, 51.7], [0.106, 0.1412, 0.0, 0.0843, 0.0352, 0.0401, 25.1], [0.2201, 0.1561, 0.0, 0.0791, 0.0289, 0.0401, -1.5], [0.3268, 0.1208, 0.0, 0.0742, 0.023, 0.0401, -28.1], [0.3973, 0.0499, 0.0, 0.0616, 0.0209, 0.0401, -54.7], [0.0, 0.0, 0.0, 0.0545, 0.0545, 0.0401, 51.7]]
color = [0.88, 0.62, 0.1]
"#,
    },
    Linkage {
        model: "670",
        original: "6a4a30e56d3596258bd3ef0f8e86a6e4d8b4915e104a6b4fb66cd4966dd26f5f",
        updated: "77d992a9ee6ec5c116f1771e951fb09ffd01dd85345283018f74fc52efecbb46",
        tables: r#"pins = [[0.493, -0.0869], [0.6379, 0.7347]]
bracket_mass = 0
[coupler]
drop = 0.5006
pitch = 0.8343
pin_diameter = 0.096
pin_half_length = 0.3143
mass = 644
curl = 10.0
boxes = [[0.2364, 0.4148, 0.0417, 0.0556, 0.6095, 0.2086], [-0.2364, 0.4148, 0.0417, 0.0556, 0.6095, 0.2086], [0.0, 0.4171, 0.2503, 0.292, 0.6396, 0.0556], [0.0, 1.0828, 0.3431, 0.0324, 0.1041, 0.1434]]
jaw_x = [0.1112, 0.2364]
jaws = [
  [0.5353, 0.3602, 0.5214, 0.0821, 0.0],
  [-0.0256, 0.371, 0.0716, 0.0417, 29.1],
  [0.356, 0.5423, 0.2975, 0.0973, 0.0],
  [0.6903, 0.5136, 0.0417, 0.1226, 37.4],
  [-0.0404, 0.5992, 0.0987, 0.0404, 0.0],
  [0.4379, 0.6674, 0.1598, 0.0278, 0.0],
  [0.9747, 0.5214, 0.0821, 0.0764, 0.0],
  [0.94, 0.6354, 0.0278, 0.0535, -24.6],
  [1.008, 0.6501, 0.0487, 0.0522, 0.0],
]
housing = [[0.132, 0.4623, 0.6987, 0.0904, 0.0939, 0.0313], [-0.132, 0.4623, 0.6987, 0.0904, 0.0939, 0.0313], [0.0, 0.9977, 0.6848, 0.1112, 0.0591, 0.0173]]
wedge = [0.0973, 0.6326, 0.9941, 0.559, 0.6674]
wedge_travel = 0.3615
wedge_drawn_travel = 0.2642
wedge_stroke_s = 0.6
lock_reach = 0.3691
assist_s = 0.5
turn_s = 1.0
ask_reach = 4.0
keep_reach = 8.0
[tiltrotator]
mesh = "tiltrotator.mesh"
tilt_at = [0.554, 0.4171]
rotate_drop = 0.2433
lower_at = [-0.2294, -0.4171]
lower_jaws = [
  [0.5353, 0.3602, 0.5214, 0.0821, 0.0],
  [-0.0256, 0.371, 0.0716, 0.0417, 29.1],
  [0.2655, 0.5423, 0.2072, 0.0973, 0.0],
  [0.5632, 0.4971, 0.0904, 0.0522, 0.0],
  [0.6967, 0.457, 0.0417, 0.1226, 60.0],
  [-0.0404, 0.5992, 0.0987, 0.0404, 0.0],
  [0.9747, 0.5214, 0.0821, 0.0764, 0.0],
  [0.94, 0.6354, 0.0278, 0.0535, -24.6],
  [1.008, 0.6501, 0.0487, 0.0522, 0.0],
]
lower_housing = [[0.0, 0.9977, 0.6848, 0.1112, 0.0591, 0.0173]]
cylinders = [[0.4719, 0.2083, 0.269, 0.4288, -0.2081, 0.2504], [-0.4689, 0.2083, 0.269, -0.4288, -0.2081, 0.249]]
frame_boxes = [[0.2642, 0.4296, 0.1181, 0.0209, 0.5964, 0.285], [-0.2642, 0.4296, 0.1181, 0.0209, 0.5964, 0.285], [0.0, 0.431, 0.3893, 0.3546, 0.5979, 0.0278], [0.3268, 0.2083, 0.2909, 0.0279, 0.2364, 0.1262], [-0.3268, 0.2083, 0.2909, 0.0278, 0.2364, 0.1262], [0.0, 0.3823, 0.5899, 0.3103, 0.4937, 0.1728], [0.4697, 0.2084, 0.2689, 0.1151, 0.1781, 0.0903], [-0.4681, 0.2084, 0.2689, 0.1136, 0.1781, 0.0903]]
tilt_boxes = [[0.0, -0.0417, 0.1251, 0.4171, 0.5284, 0.1808]]
rotor_boxes = [[0.0, 0.0, 0.0306, 0.4032, 0.4032, 0.0173], [0.0, 0.0158, 0.1228, 0.361, 0.2799, 0.0556]]
frame_mass = 802
tilt_mass = 642
rotor_mass = 962
inertia_scale = 10
curl_max_deg = 117
tilt_max_deg = 40
hold_torque = 118373
hold_damping = 2
grade_gain = 10
grade_dead = 0.005
grade_least = 0.3
tilt_rate = 0.375
tilt_torque = 236745
rotate_rate = 0.6
rotate_torque = 63110
grip_pin = [0.3615, 0.6118, 0.1181]
grip_closed_deg = 8.0
grip_open_deg = 100.0
grip_rate = 1.5
grip_torque = 47360
switch_reach = 1.2305
grip_mass = [107, 53]
grip_cylinders = [[0.4032, -0.1947, 0.1181, 0.0368, 0.0506, 0.0], [-0.4032, -0.1947, 0.1181, -0.0368, 0.0506, 0.0]]
grip_boxes_l = [[-0.0145, 0.1377, 0.0, 0.1501, 0.0746, 0.0695, 128.3], [-0.1838, 0.245, 0.0, 0.1463, 0.061, 0.0695, 154.9], [-0.3817, 0.2708, 0.0, 0.1372, 0.0501, 0.0695, -178.5], [-0.5669, 0.2096, 0.0, 0.1287, 0.0399, 0.0695, -151.9], [-0.6891, 0.0866, 0.0, 0.1068, 0.0363, 0.0695, -125.3], [0.0, 0.0, 0.0, 0.0945, 0.0945, 0.0695, 128.3]]
grip_boxes_r = [[0.0145, 0.1377, 0.0, 0.1501, 0.0746, 0.0695, 51.7], [0.1838, 0.245, 0.0, 0.1463, 0.061, 0.0695, 25.1], [0.3817, 0.2708, 0.0, 0.1372, 0.0501, 0.0695, -1.5], [0.5669, 0.2096, 0.0, 0.1287, 0.0399, 0.0695, -28.1], [0.6891, 0.0866, 0.0, 0.1068, 0.0363, 0.0695, -54.7], [0.0, 0.0, 0.0, 0.0945, 0.0945, 0.0695, 51.7]]
color = [0.88, 0.62, 0.1]
"#,
    },
    Linkage {
        model: "870",
        original: "9ef3aa550a0bfa40b50c9445126de416fbe57c90dc47ec30fa90bb40061fd6df",
        updated: "b0d9cba110aefa4125197f09f4f0a1a56fb15f838fccd0949694d1ecef2fac30",
        tables: r#"pins = [[0.4909, -0.0866], [0.6352, 0.7317]]
bracket_mass = 0
[coupler]
drop = 0.4985
pitch = 0.8309
pin_diameter = 0.0956
pin_half_length = 0.313
mass = 783
curl = 10.0
boxes = [[0.2354, 0.4131, 0.0415, 0.0554, 0.607, 0.2077], [-0.2354, 0.4131, 0.0415, 0.0554, 0.607, 0.2077], [0.0, 0.4154, 0.2493, 0.2908, 0.637, 0.0554], [0.0, 1.0785, 0.3417, 0.0322, 0.1037, 0.1428]]
jaw_x = [0.1108, 0.2354]
jaws = [
  [0.5331, 0.3587, 0.5193, 0.0817, 0.0],
  [-0.0255, 0.3695, 0.0713, 0.0415, 29.1],
  [0.3545, 0.5401, 0.2963, 0.0969, 0.0],
  [0.6875, 0.5115, 0.0415, 0.1221, 37.4],
  [-0.0402, 0.5968, 0.0983, 0.0402, 0.0],
  [0.4362, 0.6647, 0.1592, 0.0277, 0.0],
  [0.9707, 0.5193, 0.0817, 0.0761, 0.0],
  [0.9362, 0.6329, 0.0277, 0.0533, -24.6],
  [1.0039, 0.6474, 0.0485, 0.052, 0.0],
]
housing = [[0.1315, 0.4604, 0.6958, 0.0901, 0.0935, 0.0311], [-0.1315, 0.4604, 0.6958, 0.0901, 0.0935, 0.0311], [0.0, 0.9936, 0.682, 0.1108, 0.0588, 0.0173]]
wedge = [0.0969, 0.63, 0.9901, 0.5568, 0.6647]
wedge_travel = 0.3601
wedge_drawn_travel = 0.2631
wedge_stroke_s = 0.6
lock_reach = 0.3677
assist_s = 0.5
turn_s = 1.0
ask_reach = 4.0
keep_reach = 8.0
[tiltrotator]
mesh = "tiltrotator.mesh"
tilt_at = [0.5517, 0.4154]
rotate_drop = 0.2423
lower_at = [-0.2284, -0.4154]
lower_jaws = [
  [0.5331, 0.3587, 0.5193, 0.0817, 0.0],
  [-0.0255, 0.3695, 0.0713, 0.0415, 29.1],
  [0.2645, 0.5401, 0.2064, 0.0969, 0.0],
  [0.5609, 0.4951, 0.0901, 0.052, 0.0],
  [0.6939, 0.4552, 0.0415, 0.1221, 60.0],
  [-0.0402, 0.5968, 0.0983, 0.0402, 0.0],
  [0.9707, 0.5193, 0.0817, 0.0761, 0.0],
  [0.9362, 0.6329, 0.0277, 0.0533, -24.6],
  [1.0039, 0.6474, 0.0485, 0.052, 0.0],
]
lower_housing = [[0.0, 0.9936, 0.682, 0.1108, 0.0588, 0.0173]]
cylinders = [[0.47, 0.2075, 0.2679, 0.4271, -0.2072, 0.2494], [-0.467, 0.2075, 0.2679, -0.4271, -0.2072, 0.248]]
frame_boxes = [[0.2631, 0.4278, 0.1176, 0.0208, 0.594, 0.2838], [-0.2631, 0.4278, 0.1176, 0.0208, 0.594, 0.2838], [0.0, 0.4293, 0.3878, 0.3532, 0.5955, 0.0277], [0.3255, 0.2075, 0.2897, 0.0278, 0.2354, 0.1257], [-0.3255, 0.2075, 0.2897, 0.0277, 0.2354, 0.1257], [0.0, 0.3808, 0.5875, 0.3091, 0.4917, 0.1721], [0.4678, 0.2076, 0.2678, 0.1146, 0.1773, 0.09], [-0.4662, 0.2076, 0.2678, 0.1131, 0.1773, 0.09]]
tilt_boxes = [[0.0, -0.0415, 0.1246, 0.4154, 0.5262, 0.18]]
rotor_boxes = [[0.0, 0.0, 0.0305, 0.4016, 0.4016, 0.0173], [0.0, 0.0157, 0.1223, 0.3596, 0.2788, 0.0554]]
frame_mass = 974
tilt_mass = 780
rotor_mass = 1168
inertia_scale = 10
curl_max_deg = 117
tilt_max_deg = 40
hold_torque = 143158
hold_damping = 2
grade_gain = 10
grade_dead = 0.005
grade_least = 0.3
tilt_rate = 0.375
tilt_torque = 286315
rotate_rate = 0.6
rotate_torque = 76324
grip_pin = [0.3601, 0.6093, 0.1176]
grip_closed_deg = 8.0
grip_open_deg = 100.0
grip_rate = 1.5
grip_torque = 57276
switch_reach = 1.2255
grip_mass = [130, 65]
grip_cylinders = [[0.4016, -0.1939, 0.1176, 0.0366, 0.0504, 0.0], [-0.4016, -0.1939, 0.1176, -0.0366, 0.0504, 0.0]]
grip_boxes_l = [[-0.0145, 0.1371, 0.0, 0.1495, 0.0743, 0.0692, 128.3], [-0.1831, 0.244, 0.0, 0.1457, 0.0608, 0.0692, 154.9], [-0.3802, 0.2697, 0.0, 0.1366, 0.0499, 0.0692, -178.5], [-0.5646, 0.2087, 0.0, 0.1282, 0.0397, 0.0692, -151.9], [-0.6863, 0.0863, 0.0, 0.1064, 0.0362, 0.0692, -125.3], [0.0, 0.0, 0.0, 0.0941, 0.0941, 0.0692, 128.3]]
grip_boxes_r = [[0.0145, 0.1371, 0.0, 0.1495, 0.0743, 0.0692, 51.7], [0.1831, 0.244, 0.0, 0.1457, 0.0608, 0.0692, 25.1], [0.3802, 0.2697, 0.0, 0.1366, 0.0499, 0.0692, -1.5], [0.5646, 0.2087, 0.0, 0.1282, 0.0397, 0.0692, -28.1], [0.6863, 0.0863, 0.0, 0.1064, 0.0362, 0.0692, -54.7], [0.0, 0.0, 0.0, 0.0941, 0.0941, 0.0692, 51.7]]
color = [0.88, 0.62, 0.1]
"#,
    },
];
fn plain(p: &Path) -> bool {
    let Ok(meta) = fs::symlink_metadata(p) else {
        return false;
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return false;
        }
    }
    meta.is_file() && !meta.is_symlink()
}
pub(crate) const EMPTY_GRADER_CARD: &str = "f10e6c4bce6700708d8a10360ab842dc3e9b2ac23e3b62935dddfac7dde1c246";

pub fn empty_grader(mods: &Path) -> bool {
    let d = mods.join("grader120m");
    let p = d.join("mod.toml");
    plain_dir(&d)
        && plain(&p)
        && fs::read_dir(d).is_ok_and(|ls| ls.count() == 1)
        && sha_file(&p).as_deref()
            == Ok(EMPTY_GRADER_CARD)
}

fn replace(game: &Path, p: &Path, before: &[u8], after: &[u8]) -> Res<()> {
    let parent = p.parent().ok_or("Missing parent")?;
    let backup = game.join("Spawner backups");
    if !backup.exists() {
        fs::create_dir(&backup).map_err(|e| e.to_string())?;
    }
    if !plain_dir(&backup) {
        return Err("Check Spawner backups".into());
    }
    let backup_dir = tempfile::Builder::new()
        .prefix("equipment-020-")
        .tempdir_in(&backup)
        .map_err(|e| e.to_string())?
        .keep();
    let original = backup_dir.join(p.file_name().ok_or("Missing filename")?);
    let work = || -> std::io::Result<()> {
        fs::write(&original, before)?;
        let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
        tmp.write_all(after)?;
        tmp.as_file().sync_all()?;
        if !plain(p)
            || fs::read(&original)? != before
            || fs::read(p)? != before
            || game_running(game)
        {
            return Err(std::io::Error::other("File changed or game started"));
        }
        tmp.persist(p).map_err(|e| e.error)?;
        Ok(())
    };
    work().map_err(|e| format!("{}: {e}", p.display()))
}
fn upgrade(link: &Linkage, src: &[u8]) -> Option<Vec<u8>> {
    if sha_bytes(src) != link.original {
        return None;
    }
    let text = std::str::from_utf8(src).ok()?;
    let (head, tail) = text.split_once("[[recovery]]")?;
    // The original parked poses can ground the bucket before the depot can fit it.
    let mut head = head.to_string();
    for (key, angle) in [
        (
            "boom_start_deg",
            if link.model == "350" { "56.0" } else { "45.0" },
        ),
        ("stick_start_deg", "120.0"),
        ("bucket_start_deg", "100.0"),
    ] {
        let i = head.find(&format!("{key} = "))?;
        let end = i + head[i..].find('\n')?;
        head.replace_range(i..end, &format!("{key} = {angle}"));
    }
    let out = format!("{head}{}[[recovery]]{tail}", link.tables).into_bytes();
    (sha_bytes(&out) == link.updated).then_some(out)
}
fn migrate(game: &Path) -> Res<Vec<String>> {
    let mods = game.join("mods");
    let mut result = Vec::new();
    if !plain_dir(&mods) {
        return Ok(result);
    }

    for link in LINKAGES {
        let id = format!("hitachi_zx{}", link.model);
        let dir = mods.join(&id);
        let machines = dir.join("machines");
        let p = machines.join(format!("excavator_zx{}.toml", link.model));
        if !plain_dir(&dir)
            || !plain_dir(&machines)
            || !plain(&p)
            || mods.join(".installed").join(format!("{id}.toml")).exists()
        {
            continue;
        }
        let src = fs::read(&p).map_err(|e| e.to_string())?;
        if let Some(new) = upgrade(link, &src) {
            replace(game, &p, &src, &new)?;
            result.push(format!("Updated ZX{} linkage.", link.model));
        }
    }
    let order = mods.join("loadorder.toml");
    if empty_grader(&mods) && plain(&order) {
        let src = fs::read_to_string(&order).map_err(|e| e.to_string())?;
        let mut doc = src
            .parse::<toml_edit::DocumentMut>()
            .map_err(|e| e.to_string())?;
        let mut changed = false;
        for key in ["order", "off"] {
            if let Some(a) = doc.get_mut(key).and_then(|i| i.as_array_mut()) {
                for i in (0..a.len()).rev() {
                    if a.get(i).and_then(|v| v.as_str()) == Some("grader120m") {
                        a.remove(i);
                        changed = true;
                    }
                }
            }
        }
        if changed {
            replace(game, &order, src.as_bytes(), doc.to_string().as_bytes())?;
            result.push("Cleared the empty 120M entry.".into());
        }
    }
    Ok(result)
}
pub fn repair(game: &Path) -> Vec<String> {
    if game_running(game) || !game_by_exe(game).0.is_some_and(|g| g.build == 27535554) {
        return vec![];
    }
    migrate(game).unwrap_or_else(|e| vec![format!("Equipment repair needs attention. {e}")])
}

// The original site lists variants by kind only. Existing installations can
// predate dependency discovery. Never silently change a player's switches.
const REQUIRED: [&str; 8] = [
    "dozer_d6n",
    "dozer_grader",
    "truck_f350",
    "hauler_t800",
    "hauler_ta230",
    "excavator_r924",
    "excavator_jcb220x",
    "medium_loader_l90_hightip",
];
pub fn check_map(game: &Path) -> Res<()> {
    let mods = game.join("mods");
    let site = mods.join("emberfall_valley/sites/emberfall/emberfall.toml");
    if !plain(&site)
        || sha_file(&site).as_deref()
            != Ok("665e3ad6faa67b187c4ecc34ebf30b12a9254d422ac41549cadc0a7c519615c1")
    {
        return Ok(());
    }
    let active: Vec<_> = list_mods(game).into_iter().filter(|m| m.on).collect();
    if !active.iter().any(|m| m.id == "emberfall_valley") {
        return Ok(());
    }
    let available: std::collections::BTreeSet<_> = active
        .iter()
        .flat_map(|m| locked::walk_all(&mods.join(&m.id)))
        .map(|(rel, _)| rel)
        .filter(|rel| rel.ends_with(".toml"))
        .collect();
    let missing: Vec<_> = REQUIRED
        .iter()
        .filter(|stem| {
            !available.contains(&format!("machines/{stem}.toml"))
                && !available.contains(&format!("sites/emberfall/machines/{stem}.toml"))
        })
        .copied()
        .collect();
    if missing.is_empty() {
        Ok(())
    } else {
        Err(format!("Emberfall Valley needs {}. Toggle the map off and back on to enable installed machines, install missing providers, or leave the map off.",missing.join(", ")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn zx_tables() {
        for link in LINKAGES {
            let t = format!("[bucket]\n{}", link.tables)
                .parse::<toml::Table>()
                .unwrap();
            assert_eq!(t["bucket"]["pins"].as_array().unwrap().len(), 2);
            for (group, field) in [
                ("coupler", "boxes"),
                ("coupler", "jaws"),
                ("tiltrotator", "frame_boxes"),
                ("tiltrotator", "lower_jaws"),
            ] {
                assert!(!t[group][field].as_array().unwrap().is_empty())
            }
            assert!(upgrade(link, b"custom").is_none());
        }
    }
    #[test]
    fn custom_grader_is_kept() {
        let d = tempfile::tempdir().unwrap();
        let m = d.path().join("grader120m");
        fs::create_dir(&m).unwrap();
        fs::write(m.join("mod.toml"), "id = 'grader120m'").unwrap();
        assert!(!empty_grader(d.path()));
    }
}
