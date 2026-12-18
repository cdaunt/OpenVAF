//! Compiled OSDI consumer for fixed real parameter arrays.
use std::ptr;

use camino::Utf8PathBuf;
use mini_harness::Result;

use crate::load::{
    osdi_str, EvalFlags, ACCESS_FLAG_INSTANCE, ACCESS_FLAG_READ, ACCESS_FLAG_SET,
    JACOBIAN_ENTRY_RESIST_CONST, PARA_KIND_INST, PARA_KIND_MASK, PARA_KIND_MODEL, PARA_TY_MASK,
    PARA_TY_REAL,
};
use crate::{compile_and_load_modules, compiles};

pub fn consumer() -> Result<()> {
    // Declaration order defines contiguous storage order for both directions,
    // including nonzero and negative bounds. Integer initializers convert to real.
    for (case, range, indices, defaults, default_values) in [
        ("ascending", "0:1", [0, 1], "1.0, 4.0", [1.0, 4.0]),
        ("descending", "3:2", [3, 2], "1, 4", [1.0, 4.0]),
        ("negative", "-2:-1", [-2, -1], "1, 4.0", [1.0, 4.0]),
        ("expressions", "0:1", [0, 1], "unit, 4*unit", [1.0, 4.0]),
        ("boolean", "0:1", [0, 1], "1<2, 0<1", [1.0, 1.0]),
    ] {
        for instance in [false, true] {
            for compact in [false, true] {
                let attr = if instance { "(* type=\"instance\" *)" } else { "" };
                let src = format!(
                    r#"`include "disciplines.vams"
module parameter_arrays(p,q);
    inout p,q;
    electrical p,q;
    parameter real unit = 1.0;
    {attr} parameter real port_references[{range}] = '{{{defaults}}};
    parameter real derived = port_references[{first}] + port_references[{second}];
    analog begin
        I(p) <+ V(p) / port_references[{first}];
        I(q) <+ V(q) / port_references[{second}];
        I(p) <+ $param_given(port_references);
    end
endmodule
"#,
                    first = indices[0],
                    second = indices[1]
                );
                let file = Utf8PathBuf::try_from(std::env::temp_dir())?
                    .join(format!("openvaf_parameter_arrays_{case}_{instance}_{compact}.va"));
                std::fs::write(&file, src)?;
                let desc = &compile_and_load_modules(&file, compact)[0];
                let id = desc.param_id("port_references");
                let meta = &desc.params()[id as usize];
                assert_eq!(meta.len, 2);
                assert_eq!(meta.flags & PARA_TY_MASK, PARA_TY_REAL);
                assert_eq!(
                    meta.flags & PARA_KIND_MASK,
                    if instance { PARA_KIND_INST } else { PARA_KIND_MODEL }
                );
                assert_eq!(
                    desc.params()
                        .iter()
                        .filter(|p| unsafe { osdi_str(*p.name) }.starts_with("port_references"))
                        .count(),
                    1
                );
                assert_eq!(desc.num_nodes, 2, "array parameters introduce no unknowns");
                assert_eq!(desc.num_terminals, 2);
                assert_eq!(desc.num_jacobian_entries, 2);
                assert!(desc
                    .matrix_entries()
                    .iter()
                    .all(|e| e.flags & JACOBIAN_ENTRY_RESIST_CONST != 0));
                for model_values in [None, Some([2.0, 8.0])] {
                    let model = desc.new_model();
                    assert_eq!(desc.given_flag_model(model.data, id), 0);
                    if let Some(values) = model_values {
                        let data = desc
                            .access(ptr::null_mut(), model.data, id, ACCESS_FLAG_SET)
                            .cast::<f64>();
                        assert!(!data.is_null());
                        // One access gives contiguous storage for both elements.
                        unsafe {
                            ptr::copy_nonoverlapping(values.as_ptr(), data, 2);
                        }
                    }
                    model.process_params()?;
                    let values = model_values.unwrap_or(default_values);
                    let data = desc
                        .access(ptr::null_mut(), model.data, id, ACCESS_FLAG_READ)
                        .cast::<f64>();
                    assert_eq!(unsafe { std::slice::from_raw_parts(data, 2) }, values);
                    assert_eq!(
                        desc.given_flag_model(model.data, id),
                        u32::from(model_values.is_some())
                    );
                    if !instance {
                        let derived = desc
                            .access(
                                ptr::null_mut(),
                                model.data,
                                desc.param_id("derived"),
                                ACCESS_FLAG_READ,
                            )
                            .cast::<f64>();
                        assert_eq!(unsafe { *derived }, values[0] + values[1]);
                    }
                    for inst_values in
                        [None, Some([5.0, 10.0])].into_iter().filter(|v| instance || v.is_none())
                    {
                        let mut inst = model.new_instance();
                        if let Some(values) = inst_values {
                            let data = desc
                                .access(
                                    inst.data,
                                    model.data,
                                    id,
                                    ACCESS_FLAG_SET | ACCESS_FLAG_INSTANCE,
                                )
                                .cast::<f64>();
                            assert!(!data.is_null());
                            unsafe {
                                ptr::copy_nonoverlapping(values.as_ptr(), data, 2);
                            }
                        }
                        let mut sim = inst.mock_simulation(&model, 2, 300.0)?;
                        let expected = inst_values.unwrap_or(values);
                        if instance {
                            let data = desc
                                .access(inst.data, model.data, id, ACCESS_FLAG_INSTANCE)
                                .cast::<f64>();
                            assert_eq!(unsafe { std::slice::from_raw_parts(data, 2) }, expected);
                            assert_eq!(
                                desc.given_flag_instance(inst.data, id),
                                u32::from(inst_values.is_some())
                            );
                        }
                        sim.set_voltage("p", 6.0);
                        sim.set_voltage("q", -12.0);
                        assert!(inst.eval(&model, &mut sim, EvalFlags::empty()).is_empty());
                        inst.load_dae(&model, &mut sim);
                        // Independent Ohm's law expectations, with distinct voltages,
                        // values and signs to catch element swapping or scalar aliasing.
                        assert_eq!(
                            sim.read_residual("p"),
                            (
                                6.0 / expected[0]
                                    + f64::from(model_values.is_some() || inst_values.is_some()),
                                0.0
                            )
                        );
                        assert_eq!(sim.read_residual("q"), (-12.0 / expected[1], 0.0));
                        assert_eq!(sim.read_jacobian("p", "p"), (1.0 / expected[0], 0.0));
                        assert_eq!(sim.read_jacobian("q", "q"), (1.0 / expected[1], 0.0));
                    }
                }
            }
        }
    }
    Ok(())
}

pub fn diagnostics() -> Result<()> {
    for (case, declaration, read) in [
        ("bare_laplace", "parameter real r[0:1] = '{1.0, 4.0};", "laplace_nd(V(p), r, '{1.0})"),
        ("too_large", "parameter real r[0:65535] = '{1.0, 4.0};", "r[0]"),
        ("short", "parameter real r[0:1] = '{1.0};", "r[0]"),
        ("long", "parameter real r[0:1] = '{1.0, 2.0, 3.0};", "r[0]"),
        ("empty", "parameter real r[0:1] = '{};", "r[0]"),
        ("high", "parameter real r[0:1] = '{1.0, 4.0};", "r[2]"),
        ("low", "parameter real r[0:1] = '{1.0, 4.0};", "r[-1]"),
        ("dynamic", "parameter real r[0:1] = '{1.0, 4.0}; integer i;", "r[i]"),
        ("expression_index", "parameter real r[0:1] = '{1.0, 4.0};", "r[0+1]"),
        (
            "multidimensional",
            "parameter real r[0:1][0:1] = '{'{1.0, 4.0}, '{2.0, 3.0}};",
            "r[0][0]",
        ),
        ("nested", "parameter real r[0:1] = '{'{1.0}, '{4.0}};", "r[0]"),
        ("variable_bounds", "parameter integer n=1; parameter real r[0:n] = '{1.0, 4.0};", "r[0]"),
        ("integer", "parameter integer r[0:1] = '{1, 4};", "r[0]"),
        ("inferred", "parameter r = '{1.0, 4.0};", "r[0]"),
        ("constraints", "parameter real r[0:1] = '{1.0, 4.0} from [0:inf];", "r[0]"),
        ("non_array", "parameter real r[0:1] = 1.0;", "r[0]"),
        ("string", "parameter real r[0:1] = '{\"x\", \"y\"};", "r[0]"),
    ] {
        let file = Utf8PathBuf::try_from(std::env::temp_dir())?
            .join(format!("openvaf_parameter_arrays_error_{case}.va"));
        std::fs::write(&file, format!("`include \"disciplines.vams\"\nmodule bad(p); inout p; electrical p; {declaration}\n analog I(p) <+ V(p) / {read}; endmodule"))?;
        assert!(!compiles(&file, true), "{case} must produce a diagnostic");
    }
    Ok(())
}
