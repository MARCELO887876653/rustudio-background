"""Create an isolated V19 test application; keep native/JNI class names unchanged."""
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

ANDROID = "http://schemas.android.com/apk/res/android"
ET.register_namespace("android", ANDROID)
def attr(name):
    return "{" + ANDROID + "}" + name

def isolate(root):
    if root.tag != "manifest" or root.get("package") != "io.github.rippelz.rustudio":
        raise ValueError("Unexpected original package; refusing to alter manifest")
    root.set("package", "io.github.rippelz.rustudio.v19qa")
    app = root.find("application")
    if app is None:
        raise ValueError("Missing application")
    app.set(attr("label"), "RuStudio V19 QA")
    app.set(attr("allowBackup"), "false")
    for permission in root.findall("uses-permission"):
        if permission.get(attr("name")) == "android.permission.REQUEST_INSTALL_PACKAGES":
            root.remove(permission)
    for activity in app.findall("activity"):
        if activity.get(attr("name")) != "io.github.rippelz.rustudio.RustudioActivity":
            raise ValueError("Unexpected activity class")
        activity.set(attr("label"), "RuStudio V19 QA")
        for intent in activity.findall("intent-filter"):
            actions = {action.get(attr("name")) for action in intent.findall("action")}
            # QA does not intercept the user's place files or external test intents.
            if "android.intent.action.MAIN" not in actions:
                activity.remove(intent)
    return root

if __name__ == "__main__":
    path = Path(sys.argv[1])
    tree = ET.parse(path)
    isolate(tree.getroot())
    tree.write(path, encoding="utf-8", xml_declaration=True)
