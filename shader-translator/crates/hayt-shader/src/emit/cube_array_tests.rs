//! Tests for cube-array lowering (`Options::cube_arrays`, `lower::cube_array`) and for lookups that are
//! given the direction they began with (`lower::cube`).

use super::lower;
use crate::native::{ComputeIo, HwStage, NativeProgram, ResourceType, RootParam, RootType, StageIo, UsedResource};
use crate::{gfx10, io, ir, resource, structure};

const SAMPLE_LZ: u32 = 0xF09C_0F00;
const SAMPLE_L: u32 = 0xF090_0F00;
const CUBE: u32 = 3 << 3;
const ARRAY: u32 = 5 << 3;

fn program(before: &[u32], sample: u32) -> Vec<u32> {
    let mut code = vec![
        0xBE84_0300, // s_mov_b32 s4, s0
        0xBE85_0380, // s_mov_b32 s5, 0
        0xF40C_0302,
        0xFA00_0000, // s_load_dwordx8 s[12:19], s[4:5], 0x0
        0xF408_0502,
        0xFA00_0020, // s_load_dwordx4 s[20:23], s[4:5], 0x20
        0xF408_0A02,
        0xFA00_0040, // s_load_dwordx4 s[40:43], s[4:5], 0x40
        0xB008_0092, // s_movk_i32 s8, 0x92
        0xBE89_03FF,
        0x00FF_F000, // s_mov_b32 s9, 0xfff000
        0xBE8A_0380, // s_mov_b32 s10, 0
        0xBE8B_0380, // s_mov_b32 s11, 0
        0x3420_0084, // v_lshlrev_b32 v16, 4, v0
        0xBF8C_C07F, // s_waitcnt lgkmcnt(0)
        0xE038_1000,
        0x8005_0C10, // buffer_load_dwordx4 v[12:15], v16, s[20:23], 0 offen
        0xBF8C_3F70, // s_waitcnt vmcnt(0)
    ];
    code.extend(before);
    code.extend([
        sample,
        0x0043_040C, // v[4:7], v[12:], s[12:19], s[8:11]
        0xBF8C_3F70, // s_waitcnt vmcnt(0)
        0xE078_1000,
        0x800A_0410, // buffer_store_dwordx4 v[4:7], v16, s[40:43], 0 offen
        0xBF81_0000, // s_endpgm
    ]);
    code
}

fn lowered(sample: u32, mac: lower::Mac) -> lower::Lowered {
    lowered_after(&[], sample, mac)
}

fn lowered_after(before: &[u32], sample: u32, mac: lower::Mac) -> lower::Lowered {
    let range = |kind, table_offset_dwords, dwords, stride| UsedResource {
        kind,
        root: RootType::Table,
        table_offset_dwords,
        lower_bound: 0,
        stride,
        dwords,
        user_data: 0,
        slot: 0,
    };
    let native = NativeProgram {
        stage: HwStage::Cs,
        wave64: false,
        vgprs: 32,
        layout: vec![RootParam {
            root: RootType::Table,
            table_offset_dwords: 0,
            sgprs: 1,
            base_register: 0,
            user_data: 0,
            slot: 0,
        }],
        used: vec![
            range(ResourceType::Srv, 0, 8, 0),
            range(ResourceType::Srv, 8, 4, 16),
            range(ResourceType::Uav, 16, 4, 0),
        ],
        io: StageIo::Cs(ComputeIo { rsrc2: 1 << 1, threads: [32, 1, 1] }),
        code: program(before, sample).iter().flat_map(|w| w.to_le_bytes()).collect(),
    };
    let p = ir::build(&native.code, native.wave64, native.vgprs).expect("ir::build");
    let st = structure::structure(&p).expect("structure");
    let res = resource::track(&p, &native.layout, native.stage, Some(&st)).expect("track");
    let io = io::raise(&p, &native).expect("io::raise");
    lower::lower(&lower::Parts {
        native: &native,
        p: &p,
        st: &st,
        io: &io,
        res: &res,
        inputs: Vec::new(),
        outputs: Vec::new(),
        prims: Vec::new(),
        mesh_stride: 0,
        atomic_locks: false,
        atomic_lock_rounds: false,
        atomic_umax: false,
        bias_as_gradients: false,
        host_wave32: false,
        narrow_waves: false,
        halves_local: Default::default(),
        mac,
        view_marks: false,
    })
    .expect("lowers")
}

fn on() -> lower::Mac {
    lower::Mac { cube_arrays: true, ..Default::default() }
}

#[test]
fn test_programs_decode_as_expected() {
    let text = |sample: u32| {
        let code: Vec<u8> = program(&[], sample).iter().flat_map(|w| w.to_le_bytes()).collect();
        let insts = gfx10::decode(&code).expect("decodes");
        insts.iter().map(|i| i.text(true)).find(|t| t.starts_with("image")).expect("a sample")
    };
    assert_eq!(text(SAMPLE_LZ | ARRAY), "image_sample_lz v[4:7], v[12:14], s[12:19], s[8:11] dmask:0xf dim:SQ_RSRC_IMG_2D_ARRAY");
    assert_eq!(text(SAMPLE_LZ | CUBE), "image_sample_lz v[4:7], v[12:14], s[12:19], s[8:11] dmask:0xf dim:SQ_RSRC_IMG_CUBE");
    assert_eq!(text(SAMPLE_L | ARRAY), "image_sample_l v[4:7], v[12:15], s[12:19], s[8:11] dmask:0xf dim:SQ_RSRC_IMG_2D_ARRAY");
}

#[test]
fn array_sample_lz_lowers_as_cube_array_with_slice_unpack() {
    let array = lowered(SAMPLE_LZ | ARRAY, on());
    assert_ne!(array.dxil, lowered(SAMPLE_LZ | ARRAY, Default::default()).dxil);
    let cube = lowered(SAMPLE_LZ | CUBE, Default::default());
    assert_eq!(array.shape.instructions, cube.shape.instructions + 5);
}

#[test]
fn other_samples_remain_unchanged() {
    for sample in [SAMPLE_LZ | CUBE, SAMPLE_L | ARRAY] {
        assert_eq!(lowered(sample, on()).dxil, lowered(sample, Default::default()).dxil, "{sample:#x}");
    }
}

const VOP3_MAD: u32 = 0x141;
const VOP3_CUBE_ID: u32 = 0x144;
const VOP3_CUBE_SC: u32 = 0x145;
const VOP3_CUBE_TC: u32 = 0x146;
const VOP3_CUBE_MA: u32 = 0x147;
const VOP3_RCP: u32 = 0x1AA;
const ONE_AND_A_HALF: u32 = 0x3FC0_0000;

fn vop3(op: u32, to: u32, abs: u32, of: [u32; 3]) -> [u32; 2] {
    [0xD400_0000 | op << 16 | abs << 8 | to, (256 + of[0]) | (256 + of[1]) << 9 | (256 + of[2]) << 18]
}

/// The place on a face of the direction v[12:14], as the console's compiler works it out, left in v[12:14].
/// `of_t` is the direction the second coordinate is worked out of.
fn place_on_a_face(of_t: [u32; 3], added: u32) -> Vec<u32> {
    let direction = [12, 13, 14];
    let mut code = vec![];
    code.extend(vop3(VOP3_CUBE_MA, 20, 0, direction));
    code.extend(vop3(VOP3_CUBE_SC, 21, 0, direction));
    code.extend(vop3(VOP3_CUBE_TC, 22, 0, of_t));
    code.extend(vop3(VOP3_CUBE_ID, 14, 0, direction));
    code.extend([0xD400_0000 | VOP3_RCP << 16 | 1 << 8 | 24, 256 + 20]); // v_rcp_f32 v24, |v20|
    code.extend([0x7E1A_02FF, added]); // v_mov_b32 v13, added
    code.extend(vop3(VOP3_MAD, 12, 0, [21, 24, 13]));
    code.push(0x3E1A_3116); // v_mac_f32 v13, v22, v24
    code
}

#[test]
fn a_lookup_is_given_the_direction_it_began_with() {
    let after = |before: &[u32]| lowered_after(before, SAMPLE_LZ | CUBE, Default::default()).shape.instructions;
    let from_a_face = after(&[]);
    assert!(after(&place_on_a_face([12, 13, 14], ONE_AND_A_HALF)) < from_a_face, "neither way is computed");
    assert!(after(&place_on_a_face([12, 13, 15], ONE_AND_A_HALF)) > from_a_face, "the coordinates are of two directions");
    assert!(after(&place_on_a_face([12, 13, 14], 0x3F80_0000)) > from_a_face, "the place was moved on the face");
}
