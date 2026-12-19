"""Compile OSDI 0.5 constness and real parameter-array regression fixtures."""

import ctypes as c
import json
import subprocess
import sys
from pathlib import Path


class Entry(c.Structure):
    _fields_ = [
        ("node_1", c.c_uint32),
        ("node_2", c.c_uint32),
        ("react_ptr_off", c.c_uint32),
        ("flags", c.c_uint32),
    ]


class DescriptorPrefix(c.Structure):
    # Prefix of the repository's openvaf/osdi/header/osdi_0_5.h.
    _fields_ = [
        ("name", c.c_char_p),
        ("num_nodes", c.c_uint32),
        ("num_terminals", c.c_uint32),
        ("nodes", c.c_void_p),
        ("num_jacobian_entries", c.c_uint32),
        ("jacobian_entries", c.POINTER(Entry)),
    ]


class SimParameters(c.Structure):
    _fields_ = [
        ("names", c.c_void_p),
        ("values", c.c_void_p),
        ("string_names", c.c_void_p),
        ("strings", c.c_void_p),
    ]


class InitInfo(c.Structure):
    _fields_ = [
        ("flags", c.c_uint32),
        ("num_errors", c.c_uint32),
        ("errors", c.c_void_p),
    ]


class InitializationPrefix(c.Structure):
    # Complete descriptor prefix through setup_instance, matching osdi_0_5.h.
    _fields_ = DescriptorPrefix._fields_ + [
        ("num_collapsible", c.c_uint32),
        ("collapsible", c.c_void_p),
        ("collapsed_offset", c.c_uint32),
        ("noise_sources", c.c_void_p),
        ("num_noise_src", c.c_uint32),
        ("num_params", c.c_uint32),
        ("num_instance_params", c.c_uint32),
        ("num_opvars", c.c_uint32),
        ("param_opvar", c.c_void_p),
        ("node_mapping_offset", c.c_uint32),
        ("jacobian_ptr_resist_offset", c.c_uint32),
        ("num_states", c.c_uint32),
        ("state_idx_off", c.c_uint32),
        ("bound_step_offset", c.c_uint32),
        ("instance_size", c.c_uint32),
        ("model_size", c.c_uint32),
        ("access", c.c_void_p),
        ("setup_model", c.c_void_p),
        ("setup_instance", c.c_void_p),
    ]


class Parameter(c.Structure):
    _fields_ = [
        ("names", c.POINTER(c.c_char_p)),
        ("num_alias", c.c_uint32),
        ("description", c.c_char_p),
        ("units", c.c_char_p),
        ("flags", c.c_uint32),
        ("length", c.c_uint32),
    ]


def initialize(library, overrides=None):
    descriptor = InitializationPrefix.in_dll(library, "OSDI_DESCRIPTORS")
    model = (c.c_double * (descriptor.model_size // 8 + 1))()
    instance = (c.c_double * (descriptor.instance_size // 8 + 1))()
    parameters, info = SimParameters(), InitInfo()
    setup_model = c.CFUNCTYPE(
        None, c.c_void_p, c.c_void_p, c.POINTER(SimParameters), c.POINTER(InitInfo)
    )
    setup_instance = c.CFUNCTYPE(
        None,
        c.c_void_p,
        c.c_void_p,
        c.c_void_p,
        c.c_double,
        c.c_uint32,
        c.POINTER(SimParameters),
        c.POINTER(InitInfo),
    )
    access = c.CFUNCTYPE(c.c_void_p, c.c_void_p, c.c_void_p, c.c_uint32, c.c_uint32)(
        descriptor.access
    )
    metadata = c.cast(descriptor.param_opvar, c.POINTER(Parameter))
    for i in range(descriptor.num_params):
        parameter = metadata[i]
        name = parameter.names[0].decode()
        if overrides and name in overrides:
            values = overrides[name]
            assert len(values) == parameter.length
            instance_flag = 4 if parameter.flags & (3 << 30) == (1 << 30) else 0
            pointer = access(instance, model, i, 1 | instance_flag)
            c.memmove(pointer, (c.c_double * len(values))(*values), 8 * len(values))
    setup_model(descriptor.setup_model)(None, model, c.byref(parameters), c.byref(info))
    assert info.num_errors == 0 and info.flags == 0, "Model initialization failed"
    setup_instance(descriptor.setup_instance)(
        None,
        instance,
        model,
        300,
        descriptor.num_terminals,
        c.byref(parameters),
        c.byref(info),
    )
    assert info.num_errors == 0 and info.flags == 0, "Instance initialization failed"
    return descriptor, model, instance


def inspect(path, affine):
    library = c.CDLL(str(path.resolve()))
    version = tuple(
        c.c_uint32.in_dll(library, name).value
        for name in ("OSDI_VERSION_MAJOR", "OSDI_VERSION_MINOR")
    )
    assert version == (0, 5), f"Expected OSDI 0.5, got {version}"
    assert c.c_uint32.in_dll(library, "OSDI_NUM_DESCRIPTORS").value == 1
    descriptor = DescriptorPrefix.in_dll(library, "OSDI_DESCRIPTORS")
    flags = [
        descriptor.jacobian_entries[i].flags
        for i in range(descriptor.num_jacobian_entries)
    ]
    assert flags, "Fixture emitted no Jacobian entries"
    for present, constant in ((4, 1), (8, 2)):
        active = [flag for flag in flags if flag & present]
        assert active, f"Fixture missing Jacobian part {present}"
        if affine:
            assert all(flag & constant for flag in active), flags
        else:
            assert any(not flag & constant for flag in active), flags
    initialize(library)
    return {
        "module": descriptor.name.decode(),
        "version": version,
        "flags": flags,
        "initialized": True,
    }


def inspect_arrays(path):
    library = c.CDLL(str(path.resolve()))
    descriptor = InitializationPrefix.in_dll(library, "OSDI_DESCRIPTORS")
    assert descriptor.num_nodes == descriptor.num_terminals == 2
    metadata = c.cast(descriptor.param_opvar, c.POINTER(Parameter))
    names = {metadata[i].names[0].decode(): i for i in range(descriptor.num_params)}
    expected = {"model_references": [1.0, 4.0], "instance_references": [2.0, 8.0]}
    assert set(names) == {*expected, "$mfactor"}
    overrides = {"model_references": [0.25, 50.0], "instance_references": [7.0, 10.0]}
    access = c.CFUNCTYPE(c.c_void_p, c.c_void_p, c.c_void_p, c.c_uint32, c.c_uint32)(
        descriptor.access
    )
    for values in (expected, overrides):
        _, model, instance = initialize(library, None if values is expected else values)
        for name, wanted in values.items():
            parameter = metadata[names[name]]
            assert parameter.length == 2 and parameter.flags & 3 == 0
            instance_flag = 4 if name == "instance_references" else 0
            assert bool(parameter.flags & (1 << 30)) == bool(instance_flag)
            pointer = access(instance, model, names[name], instance_flag)
            actual = list(c.cast(pointer, c.POINTER(c.c_double * 2)).contents)
            assert actual == wanted, (name, actual, wanted)
    return {
        "module": "parameter_arrays",
        "initialized": True,
        "defaults": expected,
        "overrides": overrides,
        "num_nodes": 2,
    }


def main():
    compiler = str(Path(sys.argv[1]).resolve())
    output = Path(sys.argv[2]).resolve()
    output.mkdir(parents=True, exist_ok=True)
    receipt = []
    for name, affine in (
        ("affine", True),
        ("nonlinear", False),
        ("parameter_arrays", None),
    ):
        artifact = output / f"{name}.osdi"
        subprocess.run(
            [
                compiler,
                "--target_cpu",
                "generic",
                str(Path(__file__).with_name(f"{name}.va").resolve()),
                "-o",
                str(artifact),
            ],
            check=True,
        )
        receipt.append(
            inspect_arrays(artifact) if affine is None else inspect(artifact, affine)
        )
    (output / "metadata-check.json").write_text(json.dumps(receipt, indent=2) + "\n")
    print(json.dumps(receipt, indent=2))


if __name__ == "__main__":
    main()
