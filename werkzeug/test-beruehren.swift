// Test T: touch only. Middle LED blue = touch the buzzer, off = let go
import CoreMIDI
import Foundation

func name(_ e: MIDIEndpointRef) -> String {
    var s: Unmanaged<CFString>?
    MIDIObjectGetStringProperty(e, kMIDIPropertyName, &s)
    return s?.takeRetainedValue() as String? ?? ""
}
func finde(_ n: Int, _ f: (Int) -> MIDIEndpointRef) -> MIDIEndpointRef? {
    (0..<n).map(f).first(where: { name($0).localizedCaseInsensitiveContains("timebuzzer") })
}
guard let src = finde(MIDIGetNumberOfSources(), MIDIGetSource),
      let dst = finde(MIDIGetNumberOfDestinations(), MIDIGetDestination) else {
    fputs("timeBuzzer not found\n", stderr); exit(1)
}
var client = MIDIClientRef(); MIDIClientCreate("sensor" as CFString, nil, nil, &client)
var port = MIDIPortRef(); MIDIOutputPortCreate(client, "out" as CFString, &port)
func send(_ bytes: [UInt8]) {
    var list = MIDIPacketList(); let p = MIDIPacketListInit(&list)
    MIDIPacketListAdd(&list, 1024, p, 0, bytes.count, bytes); MIDISend(port, dst, &list); usleep(5_000)
}
func mitte(_ r: UInt8, _ g: UInt8, _ b: UInt8) { send([0xBB, 73, r]); send([0xBB, 74, g]); send([0xBB, 75, b]) }
let start = Date()
var phase = "Vorlauf"
let lock = NSLock()
func log(_ s: String) {
    lock.lock(); print(String(format: "%5.1fs  [%@]  ", Date().timeIntervalSince(start), phase) + s); fflush(stdout); lock.unlock()
}
var inPort = MIDIPortRef()
MIDIInputPortCreateWithBlock(client, "in" as CFString, &inPort) { list, _ in
    var p = list.pointee.packet
    for _ in 0..<list.pointee.numPackets {
        let b = withUnsafeBytes(of: p.data) { Array($0.prefix(Int(p.length))) }
        var i = 0
        while i + 2 < b.count {
            if b[i] == 0xBB { log("cc\(b[i + 1]) = \(b[i + 2])") }
            i += 3
        }
        p = MIDIPacketNext(&p).pointee
    }
}
MIDIPortConnectSource(inPort, src, nil)
for i in 0..<9 { send([0xBB, UInt8(70 + i), 0]) }
let phasen: [(String, Bool)] = [("1 loslassen", false), ("2 Gehäuse seitlich berühren", true), ("3 loslassen", false),
              ("4 Knopf oben berühren, nicht drehen", true), ("5 loslassen", false), ("6 nur kurz antippen, mehrmals", true), ("7 loslassen", false)]
log("Vorlauf 15 s"); sleep(15)
for (ph, an) in phasen {
    phase = ph; log("--- \(ph)")
    if an { mitte(10, 25, 127) } else { mitte(0, 0, 0) }
    sleep(8)
}
mitte(0, 0, 0); phase = "Ende"; log("Ende")
