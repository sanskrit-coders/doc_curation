"""Book structure data helpers.

Core logic is implemented in the Rust extension (`doc_curation._core`); this
module is a thin Python shell preserving the public API.
"""

from __future__ import annotations

from doc_curation._core import (
    book_data_get_subunit_data as _get_subunit_data,
    book_data_get_subunit_list as _get_subunit_list,
    book_data_get_subunit_path_list as _get_subunit_path_list,
    book_data_dump_structure as _dump_structure,
)


def get_subunit_data(file_path, unit_path_list):
    return _get_subunit_data(str(file_path), [str(x) for x in unit_path_list])


def get_subunit_list(file_path, unit_path_list, length_fields=["length"]):
    lst = _get_subunit_list(str(file_path), [str(x) for x in unit_path_list], list(length_fields))
    if not lst:
        return []
    return range(lst[0], lst[-1] + 1)


def get_subunit_path_list(file_path, unit_path_list):
    return _get_subunit_path_list(str(file_path), [str(x) for x in unit_path_list])


def dump_structure(dir_path, output_file):
    return _dump_structure(str(dir_path), str(output_file))


if __name__ == "__main__":
    dump_structure('/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/static/vAjasaneyam/mAdhyandinam/saMhitA/Rk/sarvASh_TIkAH', output_file="/home/vvasuki/gitland/sanskrit-coders/doc_curation/doc_curation/data/book_data/vedaH/vAjasaneyi/samhitA.json")
