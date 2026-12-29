from __future__ import annotations

import re
import threading
import time
from dataclasses import dataclass
from pathlib import Path

from nativane import Align, App, MenuRole, SortOrder, State, TextAlign, Ui


@dataclass(frozen=True)
class Packet:
    key: str
    name: str
    kind: str
    seeds: int
    planned: int = 0


KINDS = ["Vegetable", "Herb", "Flower"]


def build(ui: Ui) -> None:
    packets = ui.records([], key=lambda packet: packet.key)
    packet_by_key: dict[str, Packet] = {}
    packet_order: list[str] = []
    next_number = 1
    plan_order: list[str] = []
    selection: State[list[str]] = ui.state([])
    name_value = ui.state("")
    kind_value = ui.state("Vegetable")
    seeds_value = ui.state("")
    notes_value = ui.state("")
    dirty = ui.state(False)
    test_busy = ui.state(False)
    progress_value = ui.state(0.0)
    result_value = ui.state("")
    status_value = ui.state("")
    plan_nonempty = ui.state(False)
    plan_revision = ui.state(0)
    active_sort = "name"
    sort_reverse = False

    window = ui.window().id("main").title(dirty.map(lambda changed: "Seed box *" if changed else "Seed box")).width(760).height(600)

    def set_dirty() -> None:
        dirty.set(True)

    def sort_rows(column: str, reverse: bool | None = None) -> None:
        nonlocal active_sort, sort_reverse
        if reverse is None:
            if active_sort == column:
                sort_reverse = not sort_reverse
            else:
                active_sort, sort_reverse = column, False
        else:
            active_sort, sort_reverse = column, reverse
        # First establish the name tie-break, then use a stable primary sort.
        packets.sort(key=lambda packet: (packet.name.casefold(), packet.name, packet.key))
        if active_sort == "name":
            primary = lambda packet: (packet.name.casefold(), packet.name)
        elif active_sort == "kind":
            primary = lambda packet: (packet.kind.casefold(), packet.kind)
        else:
            primary = lambda packet: packet.seeds
        packets.sort(key=primary, reverse=sort_reverse)
        name_column.sort(SortOrder.ASCENDING if column == "name" and not sort_reverse else SortOrder.DESCENDING if column == "name" else SortOrder.NONE)
        kind_column.sort(SortOrder.ASCENDING if column == "kind" and not sort_reverse else SortOrder.DESCENDING if column == "kind" else SortOrder.NONE)
        seeds_column.sort(SortOrder.ASCENDING if column == "seeds" and not sort_reverse else SortOrder.DESCENDING if column == "seeds" else SortOrder.NONE)

    name_column = ui.table_column().id("col-name").text("Name").grow(1).on_click(lambda: sort_rows("name"))
    kind_column = ui.table_column().id("col-kind").text("Kind").width(150).on_click(lambda: sort_rows("kind"))
    seeds_column = ui.table_column().id("col-seeds").text("Seeds").width(100).text_align(TextAlign.END).on_click(lambda: sort_rows("seeds"))

    plan_column = ui.column().id("plan-list").gap(6).align(Align.STRETCH)
    plan_rows = ui.scroll_view().id("plan-scroll").grow(1).child(plan_column)
    notes = ui.text_area().id("notes").accessible_label("Notes").height(120).value(notes_value).on_change(lambda text: (notes_value.set(text), set_dirty()))

    def packet_rows_changed() -> None:
        if active_sort == "name":
            sort_rows("name", sort_reverse)
        elif active_sort == "kind":
            sort_rows("kind", sort_reverse)
        else:
            sort_rows("seeds", sort_reverse)

    packets_table = (
        ui.table().id("packets").accessible_label("Packets").grow(1)
        .child(name_column).child(kind_column).child(seeds_column)
        .records(packets, lambda packet: [packet.name, packet.kind, str(packet.seeds)])
        .selection(selection).on_change(selection.set)
    )
    sort_rows("name", False)

    def current_selection() -> Packet | None:
        keys = selection.get()
        return packet_by_key.get(keys[0]) if keys else None

    def plan_packet(key: str) -> None:
        nonlocal plan_order
        packet = packet_by_key.get(key)
        if packet is None or key in plan_order:
            return
        plan_order = [*plan_order, key]
        packet_by_key[key] = Packet(packet.key, packet.name, packet.kind, packet.seeds, 1)
        packets.put(packet_by_key[key])
        render_plan()
        set_dirty()

    def remove_packet(key: str) -> None:
        nonlocal plan_order
        if key not in packet_by_key:
            return
        packet_by_key.pop(key)
        packet_order.remove(key)
        if key in plan_order:
            plan_order.remove(key)
        packets.remove(key)
        selection.set([item for item in selection.get() if item != key])
        render_plan()
        set_dirty()

    def change_plan(key: str, delta: int = 0, drop: bool = False) -> None:
        nonlocal plan_order
        packet = packet_by_key.get(key)
        if packet is None or key not in plan_order:
            return
        if drop:
            plan_order.remove(key)
            packet_by_key[key] = Packet(packet.key, packet.name, packet.kind, packet.seeds, 0)
        else:
            count = packet.planned + delta
            if not (1 <= count <= packet.seeds):
                return
            packet_by_key[key] = Packet(packet.key, packet.name, packet.kind, packet.seeds, count)
        packets.put(packet_by_key[key])
        render_plan()
        set_dirty()

    def render_plan() -> None:
        plan_column.clear()
        for key in list(plan_order):
            packet = packet_by_key.get(key)
            if packet is not None:
                plan_column.child(make_plan_row(packet))
        plan_nonempty.set(bool(plan_order))
        plan_revision.update(lambda revision: revision + 1)

    def make_plan_row(packet: Packet):
        key = packet.key
        row = ui.row().id(f"plan-row-{key}").gap(8).align(Align.CENTER)
        return (
            row.child(ui.label().id(f"plan-{key}").text(f"{packet.name}: {packet.planned}").grow(1))
            .child(ui.button().id(f"less-{key}").text("-").enabled(packet.planned > 1).on_click(lambda: change_plan(key, -1)))
            .child(ui.button().id(f"more-{key}").text("+").enabled(packet.planned < packet.seeds).on_click(lambda: change_plan(key, 1)))
            .child(ui.button().id(f"drop-{key}").text("Remove from plan").on_click(lambda: change_plan(key, drop=True)))
        )

    def on_add() -> None:
        nonlocal next_number
        packet_name = name_value.get().strip()
        seed_text = seeds_value.get()
        if not packet_name or ";" in packet_name or not re.fullmatch(r"[0-9]+", seed_text):
            return
        count = int(seed_text)
        if not 1 <= count <= 9999 or kind_value.get() not in KINDS:
            return
        key = str(next_number)
        next_number += 1
        packet = Packet(key, packet_name, kind_value.get(), count)
        packet_by_key[key] = packet
        packet_order.append(key)
        packets.put(packet)
        packet_rows_changed()
        name_value.set("")
        seeds_value.set("")
        name_input.focus()
        set_dirty()

    valid_draft = name_value.combine(seeds_value, lambda name, seeds: bool(name.strip()) and ";" not in name.strip() and bool(re.fullmatch(r"[0-9]+", seeds)) and 1 <= int(seeds) <= 9999)
    name_input = ui.text_input().id("name").accessible_label("Name").value(name_value).on_change(name_value.set).on_submit(on_add)
    seeds_input = ui.text_input().id("seeds").accessible_label("Seeds").value(seeds_value).on_change(seeds_value.set).on_submit(on_add)
    kind_input = ui.select().id("kind").accessible_label("Kind").options(KINDS).value(kind_value).on_change(kind_value.set)
    add_button = ui.button().id("add").text("Add").enabled(valid_draft).on_click(on_add)

    def menu_plan() -> None:
        packet = current_selection()
        if packet:
            plan_packet(packet.key)

    def menu_remove() -> None:
        packet = current_selection()
        if packet:
            remove_packet(packet.key)

    can_select = selection.map(lambda keys: bool(keys and keys[0] in packet_by_key))
    can_add_selected = selection.combine(plan_revision, lambda keys, _: bool(keys and keys[0] in packet_by_key and keys[0] not in plan_order))
    menu_plan_item = ui.menu_item().id("menu-plan").text("Add to plan").shortcut("Ctrl+P").enabled(can_add_selected).on_click(menu_plan)
    menu_remove_item = ui.menu_item().id("menu-remove").text("Remove").shortcut("Delete").enabled(can_select).on_click(menu_remove)
    packets_table.context_menu(ui.menu().child(ui.menu_item().id("ctx-plan").text("Add to plan").enabled(can_add_selected).on_click(menu_plan)).child(ui.menu_item().id("ctx-remove").text("Remove").enabled(can_select).on_click(menu_remove)))

    def run_test() -> None:
        packet = current_selection()
        if packet is None or test_busy.get():
            return
        test_busy.set(True)
        progress_value.set(0.0)
        result_value.set(f"Testing {packet.name} ...")

        def work() -> None:
            for step in range(1, 11):
                time.sleep(0.2)
                if not ui.post(progress_value.set, float(step * 10)):
                    return
            percent = {"Vegetable": 90, "Herb": 80, "Flower": 70}[packet.kind]
            def finish() -> None:
                result_value.set(f"{packet.name}: {percent} % germinate")
                test_busy.set(False)
            ui.post(finish)
        threading.Thread(target=work, daemon=True).start()

    test_button = ui.button().id("test").text("Germination test").enabled(selection.combine(test_busy, lambda keys, busy: bool(keys and keys[0] in packet_by_key) and not busy)).on_click(run_test)
    progress = ui.progress_bar().id("progress").accessible_label("Germination test progress").value(progress_value)
    result = ui.label().id("result").text(result_value)

    def copy_plan() -> None:
        if not plan_order:
            return
        text = "\n".join(f"{packet_by_key[key].name}: {packet_by_key[key].planned}" for key in plan_order if key in packet_by_key)
        ui.copy_text(text)
        status_value.set("Copied")

    def paste_notes() -> None:
        def pasted(text: str) -> None:
            if text:
                old = notes_value.get()
                notes_value.set(old + ("\n" if old else "") + text)
                set_dirty()
        ui.paste_text(pasted)

    copy_button = ui.button().id("copy").text("Copy plan").enabled(plan_nonempty).on_click(copy_plan)
    paste_button = ui.button().id("paste").text("Paste into notes").on_click(paste_notes)

    plan_buttons = ui.row().gap(8).child(copy_button).child(paste_button)
    plan_content = ui.column().padding(12).gap(8).align(Align.STRETCH).child(plan_rows).child(ui.label().text("Notes")).child(notes).child(plan_buttons)

    packets_page = ui.tab().key("packets").text("Packets").child(
        ui.column().padding(12).gap(8).align(Align.STRETCH)
        .child(packets_table)
        .child(ui.grid().columns(2).gap(8).align(Align.CENTER)
               .child(ui.label().text("Name")).child(name_input)
               .child(ui.label().text("Kind")).child(kind_input)
               .child(ui.label().text("Seeds")).child(seeds_input))
        .child(add_button)
        .child(ui.row().gap(8).align(Align.CENTER).child(test_button).child(progress.grow(1)))
        .child(result)
    )
    plan_page = ui.tab().key("plan").text("Plan").child(plan_content)
    tabs = ui.tabs().id("tabs").grow(1).child(packets_page).child(plan_page)

    file_menu = ui.menu().text("File")
    packet_menu = ui.menu().text("Packet")

    def reset_all() -> None:
        nonlocal plan_order, packet_order, next_number
        packets.set([])
        packet_by_key.clear()
        packet_order = []
        plan_order = []
        selection.set([])
        render_plan()
        name_value.set("")
        seeds_value.set("")
        kind_value.set("Vegetable")
        notes_value.set("")
        result_value.set("")
        progress_value.set(0.0)
        status_value.set("")
        dirty.set(False)

    def discard_prompt(then) -> None:
        if not dirty.get():
            then()
            return
        (ui.message().id("discard").text("Discard the changes?").confirm("Discard").on_confirm(then).cancel("Cancel").open(window))

    def do_new() -> None:
        reset_all()

    def open_file_dialog() -> None:
        (ui.open_dialog().id("open-dialog").on_confirm(load_file).open(window))

    def request_open() -> None:
        discard_prompt(open_file_dialog)

    def save_file(path: str) -> None:
        file_name = Path(path).name
        try:
            lines = ["seeds 1"]
            for key in packet_order:
                packet = packet_by_key[key]
                lines.append(f"{packet.name};{packet.kind};{packet.seeds};{packet.planned}")
            contents = "\n".join(lines) + "\n\n" + notes_value.get()
            Path(path).write_text(contents, encoding="utf-8", newline="")
            dirty.set(False)
            status_value.set(f"Saved {file_name}")
        except Exception:
            status_value.set(f"Cannot save {file_name}")

    def save_dialog() -> None:
        (ui.save_dialog().id("save-dialog").file_name("seeds.txt").on_confirm(save_file).open(window))

    def parse_file(path: str) -> tuple[list[Packet], str]:
        text = Path(path).read_text(encoding="utf-8")
        lines = text.split("\n")
        if not lines or lines[0] != "seeds 1":
            raise ValueError("bad header")
        try:
            separator = lines.index("", 1)
        except ValueError as error:
            raise ValueError("missing separator") from error
        loaded: list[Packet] = []
        loaded_plan: list[str] = []
        for index, line in enumerate(lines[1:separator], 1):
            fields = line.split(";")
            if len(fields) != 4:
                raise ValueError("bad packet")
            packet_name, kind, seed_text, planned_text = fields
            if not packet_name or ";" in packet_name or kind not in KINDS or not re.fullmatch(r"[0-9]+", seed_text) or not re.fullmatch(r"[0-9]+", planned_text):
                raise ValueError("bad packet")
            seed_count, planned_count = int(seed_text), int(planned_text)
            if not 1 <= seed_count <= 9999 or not (planned_count == 0 or 1 <= planned_count <= seed_count):
                raise ValueError("bad count")
            key = str(index)
            loaded.append(Packet(key, packet_name, kind, seed_count, planned_count))
            if planned_count:
                loaded_plan.append(key)
        return loaded, "\n".join(lines[separator + 1:])

    def load_file(paths: list[str]) -> None:
        nonlocal plan_order, packet_order, next_number, active_sort, sort_reverse
        path = paths[0]
        file_name = Path(path).name
        try:
            loaded, loaded_notes = parse_file(path)
            # Commit only after every part of the file has been validated.
            loaded = [Packet(str(next_number + offset), packet.name, packet.kind, packet.seeds, packet.planned) for offset, packet in enumerate(loaded)]
            next_number += len(loaded)
            packet_by_key.clear()
            packet_by_key.update({packet.key: packet for packet in loaded})
            packet_order = [packet.key for packet in loaded]
            plan_order = [packet.key for packet in loaded if packet.planned]
            packets.set(loaded)
            selection.set([])
            notes_value.set(loaded_notes)
            active_sort, sort_reverse = "name", False
            sort_rows("name", False)
            render_plan()
            dirty.set(False)
            status_value.set(f"Opened {file_name}")
        except Exception:
            status_value.set(f"Cannot open {file_name}")

    def request_close() -> None:
        discard_prompt(window.close)

    file_menu.child(ui.menu_item().id("new").text("New").shortcut("Ctrl+N").on_click(lambda: discard_prompt(do_new)))
    file_menu.child(ui.menu_item().id("open").text("Open…").shortcut("Ctrl+O").on_click(request_open))
    file_menu.child(ui.menu_item().id("save").text("Save as…").shortcut("Ctrl+S").on_click(save_dialog))
    file_menu.child(ui.menu_item().id("quit").role(MenuRole.QUIT))
    packet_menu.child(menu_plan_item)
    packet_menu.child(menu_remove_item)

    status = ui.label().id("status").text(status_value)
    window.child(ui.column().align(Align.STRETCH).child(tabs).child(status))
    window.child(file_menu).child(packet_menu)
    window.on_close_requested(request_close)

    # The plan is initially empty, and all planned rows are rebuilt after edits.
    render_plan()


if __name__ == "__main__":
    App("org.example.SeedBox").run(build)
