"""Print inputs with every field empty, for the native check's BARE_DIR.

    python3 -I scripts/print_sweep/bare_inputs.py scripts/fidelity_gate/blank-print-input out/bare-input

A form printed from such an input shows only its own text. The native check
(native_check.py, BARE_DIR) reads that print to tell the form's own text inside
a box (a row number, a code prefix, a caption inside a comb box) from a value.
"""
import glob, json, os, sys


def main(src, dst):
    os.makedirs(dst, exist_ok=True)
    count = 0
    for path in sorted(glob.glob(os.path.join(src, '*.json'))):
        data = json.load(open(path))
        print_map = data.get('print_state', {}).get('print_map')
        if isinstance(print_map, dict):
            data['print_state']['print_map'] = {key: '' for key in print_map}
        if isinstance(data.get('print_map_fields'), dict):
            data['print_map_fields'] = {key: '' for key in data['print_map_fields']}
        with open(os.path.join(dst, os.path.basename(path)), 'w') as out:
            json.dump(data, out)
        count += 1
    print(f'{count} inputs with every field empty in {dst}')


if __name__ == '__main__':
    main(sys.argv[1], sys.argv[2])
