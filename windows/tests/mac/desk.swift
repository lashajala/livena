// The hands and eyes of try.sh: moves the mouse, presses keys, lists windows, chooses sound devices.
import AppKit
import CoreAudio

let args = Array(CommandLine.arguments.dropFirst())
func number(_ i: Int) -> Double { Double(args[i])! }
func wait(_ ms: UInt32) { usleep(ms * 1000) }
let source = CGEventSource(stateID: .hidSystemState)

func mouse(_ kind: CGEventType, _ x: Double, _ y: Double) {
  CGEvent(mouseEventSource: source, mouseType: kind, mouseCursorPosition: CGPoint(x: x, y: y), mouseButton: .left)!.post(tap: .cghidEventTap)
}
let bits: [Int: UInt64] = [59: 0x40001, 58: 0x80020, 55: 0x100008, 54: 0x100010, 61: 0x80040]
func key(_ code: Int, _ down: Bool, _ flags: UInt64 = 0) {
  let e = CGEvent(keyboardEventSource: source, virtualKey: CGKeyCode(code), keyDown: down)!
  if let own = bits[code] { e.type = .flagsChanged; e.flags = CGEventFlags(rawValue: down ? own : 0) } else { e.flags = CGEventFlags(rawValue: flags) }
  e.post(tap: .cghidEventTap)
}
func object(_ id: AudioObjectID, _ what: AudioObjectPropertySelector, _ scope: AudioObjectPropertyScope = kAudioObjectPropertyScopeGlobal) -> AudioObjectPropertyAddress {
  AudioObjectPropertyAddress(mSelector: what, mScope: scope, mElement: kAudioObjectPropertyElementMain)
}

switch args.first ?? "" {
case "windows":  // "x y width height" of each window of a process that can be seen
  let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as! [[String: Any]]
  for w in list where w[kCGWindowOwnerPID as String] as? Int == Int(args[1]) {
    let b = w[kCGWindowBounds as String] as! [String: Double]
    if b["Width"]! > 50 && b["Height"]! > 30 { print(Int(b["X"]!), Int(b["Y"]!), Int(b["Width"]!), Int(b["Height"]!)) }
  }
case "click":
  mouse(.mouseMoved, number(1), number(2)); wait(150)
  mouse(.leftMouseDown, number(1), number(2)); wait(60); mouse(.leftMouseUp, number(1), number(2)); wait(400)
case "drag":  // from x y by dx dy
  mouse(.mouseMoved, number(1), number(2)); wait(200); mouse(.leftMouseDown, number(1), number(2)); wait(200)
  for i in 1...12 { mouse(.leftMouseDragged, number(1) + number(3) * Double(i) / 12, number(2) + number(4) * Double(i) / 12); wait(30) }
  wait(200); mouse(.leftMouseUp, number(1) + number(3), number(2) + number(4)); wait(500)
case "down": key(Int(args[1])!, true)
case "up": key(Int(args[1])!, false)
case "command":  // Command and another key
  key(55, true); wait(40); key(Int(args[1])!, true, 0x100008); wait(40); key(Int(args[1])!, false, 0x100008); wait(40); key(55, false); wait(300)
case "front": print(NSWorkspace.shared.frontmostApplication?.bundleIdentifier ?? "nobody")
case "devices", "cable":  // "cable": everything plays into, and is heard from, the virtual cable
  var list = object(1, kAudioHardwarePropertyDevices), size: UInt32 = 0
  AudioObjectGetPropertyDataSize(1, &list, 0, nil, &size)
  var ids = [AudioObjectID](repeating: 0, count: Int(size) / 4)
  AudioObjectGetPropertyData(1, &list, 0, nil, &size, &ids)
  for var id in ids {
    var what = object(id, kAudioObjectPropertyName), name: Unmanaged<CFString>?, n = UInt32(MemoryLayout<CFString>.size)
    AudioObjectGetPropertyData(id, &what, 0, nil, &n, &name)
    let text = name.map { $0.takeRetainedValue() as String } ?? "?"
    print(id, text)
    if args[0] == "cable" && text.contains("BlackHole") {
      for which in [kAudioHardwarePropertyDefaultInputDevice, kAudioHardwarePropertyDefaultOutputDevice, kAudioHardwarePropertyDefaultSystemOutputDevice] {
        var to = object(1, which)
        print("  chosen:", AudioObjectSetPropertyData(1, &to, 0, nil, 4, &id) == 0)
      }
    }
  }
default: print("windows, click, drag, down, up, command, front, devices or cable?"); exit(2)
}
