"""Dump the AT-SPI tree of the window titled sys.argv[1] (spike T009, Linux)."""
import sys, time
import gi
gi.require_version("Atspi", "2.0")
from gi.repository import Atspi

def walk(node, depth=0, out=None):
    try:
        role = node.get_role_name()
        name = node.get_name()
        desc = node.get_description()
        attrs = node.get_attributes() or {}
        extra = ""
        if role == "table":
            t = node.get_table_iface() if hasattr(node, "get_table_iface") else None
            try:
                extra = f" rows={Atspi.Table.get_n_rows(node)} cols={Atspi.Table.get_n_columns(node)}"
                extra += " headers=" + ",".join(
                    (Atspi.Table.get_column_header(node, c) or node).get_name()
                    for c in range(Atspi.Table.get_n_columns(node)))
            except Exception as e:  # noqa: BLE001
                extra = f" table_iface_error={e}"
        live = attrs.get("live") or attrs.get("container-live")
        print(f"SPIKE atspi {'  '*depth}{role} name={name!r} desc={desc!r}{extra}" + (f" live={live}" if live else ""))
        for i in range(node.get_child_count()):
            walk(node.get_child_at_index(i), depth + 1)
    except Exception as e:  # noqa: BLE001
        print(f"SPIKE atspi {'  '*depth}<error {e}>")

title = sys.argv[1]
desktop = Atspi.get_desktop(0)
for _ in range(20):
    for i in range(desktop.get_child_count()):
        app = desktop.get_child_at_index(i)
        for j in range(app.get_child_count()):
            win = app.get_child_at_index(j)
            if win.get_name() == title:
                print(f"SPIKE atspi app={app.get_name()!r}")
                walk(win)
                sys.exit(0)
    time.sleep(0.5)
print("SPIKE atspi window_not_found apps=" + ",".join(
    repr(desktop.get_child_at_index(i).get_name()) for i in range(desktop.get_child_count())))
sys.exit(1)
