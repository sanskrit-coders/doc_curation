"""Book structure data helpers.

Core logic is implemented in the Rust extension (`doc_curation._core`); this
module is a thin Python shell preserving the public API.
"""

import os

try:
    from doc_curation._core import (
        book_data_get_subunit_data as _get_subunit_data,
        book_data_get_subunit_list as _get_subunit_list,
        book_data_get_subunit_path_list as _get_subunit_path_list,
        book_data_dump_structure as _dump_structure,
    )
    _RUST = True
except Exception:
    _RUST = False



def get_subunit_data(file_path, unit_path_list):
    if _RUST:
        return _get_subunit_data(str(file_path), [str(x) for x in unit_path_list])
    import json, toml
    with open(file_path, 'r') as handle:
        if str(file_path).endswith('.json'):
            unit_data = json.load(handle)
        if str(file_path).endswith('.toml'):
            unit_data = toml.load(handle)
    for unit in unit_path_list:
        if str(unit) not in unit_data:
            return None
        unit_data = unit_data[str(unit)]
    return unit_data


def get_subunit_list(file_path, unit_path_list, length_fields=["length"]):
    if _RUST:
        lst = _get_subunit_list(str(file_path), [str(x) for x in unit_path_list], list(length_fields))
        if not lst:
            return []
        return range(lst[0], lst[-1] + 1)
    unit_data = get_subunit_data(file_path, unit_path_list)
    if unit_data is None:
        return []
    else:
        for field in length_fields:
            if field in unit_data:
                return range(1, unit_data[field] + 1)


def get_subunit_path_list(file_path, unit_path_list):
    if _RUST:
        return _get_subunit_path_list(str(file_path), [str(x) for x in unit_path_list])
    subunit_list = get_subunit_list(file_path, unit_path_list)
    if len(subunit_list) == 0:
        return []
    subunit_path_list = []
    for subunit in subunit_list:
        subsubunit_path_list = get_subunit_path_list(file_path=file_path, unit_path_list=unit_path_list + [subunit])
        if len(subsubunit_path_list) == 0:
            subunit_path_list.append([subunit])
        else:
            for subsubunit_path in subsubunit_path_list:
                subunit_path_list.append([subunit] + subsubunit_path)
    return subunit_path_list


def dump_structure(dir_path, output_file):
    if _RUST:
        return _dump_structure(str(dir_path), str(output_file))
    import json
    def traverse_dir(path):
        dir_structure = {}
        for item in os.listdir(path):
            item_path = os.path.join(path, item)
            if os.path.isdir(item_path):
                dir_structure[item] = traverse_dir(item_path)
            elif os.path.isfile(item_path) and item[0].isdigit():
                if 'length' not in dir_structure:
                    dir_structure['length'] = 0
                dir_structure['length'] += 1
        return dir_structure
    structure = traverse_dir(dir_path)
    with open(output_file, 'w') as file:
        json.dump(structure, file, indent=4)


if __name__ == "__main__":
    dump_structure('/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/static/vAjasaneyam/mAdhyandinam/saMhitA/Rk/sarvASh_TIkAH', output_file="/home/vvasuki/gitland/sanskrit-coders/doc_curation/doc_curation/data/book_data/vedaH/vAjasaneyi/samhitA.json")
