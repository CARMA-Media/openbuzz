// Test A: print what the timeBuzzer sends for 30 s (read-only)
import CoreMIDI
import Foundation

func name(_ e: MIDIEndpointRef) -> String {
    var s: Unmanaged<CFString>?
    MIDIObjectGetStringProperty(e, kMIDIPropertyName, &s)
    return s?.takeRetainedValue() as String? ?? ""
}
print("Quellen:", (0..<MIDIGetNumberOfSources()).map { name(MIDIGetSource($0)) })
print("Ziele:", (0..<MIDIGetNumberOfDestinations()).map { name(MIDIGetDestination($0)) })
guard let src = (0..<MIDIGetNumberOfSources()).map(MIDIGetSource)
    .first(where: { name($0).localizedCaseInsensitiveContains("timebuzzer") }) else {
    fputs("timeBuzzer source not found\n", stderr); exit(1)
}
var client = MIDIClientRef(); MIDIClientCreate("lauschen" as CFString, nil, nil, &client)
var inPort = MIDIPortRef()
let start = Date()
var anzahl: [String: Int] = [:]
var letzte: [String: [UInt8]] = [:]
MIDIInputPortCreateWithBlock(client, "in" as CFString, &inPort) { list, _ in
    var p = list.pointee.packet
    for _ in 0..<list.pointee.numPackets {
        let bytes = withUnsafeBytes(of: p.data) { Array($0.prefix(Int(p.length))) }
        var i = 0
        while i + 2 < bytes.count + 0 && i < bytes.count {
            let msg = Array(bytes[i..<min(i + 3, bytes.count)])
            let key = msg.count >= 2 ? String(format: "%02X cc%d", msg[0], msg[1]) : "?"
            anzahl[key, default: 0] += 1
            // proximity repeats every ~1.5 s: print only changes
            if letzte[key] != msg {
                print(String(format: "%5.1fs  ", Date().timeIntervalSince(start)) + msg.map { String(format: "%02X", $0) }.joined(separator: " ") + "  (\(key) val=\(msg.count > 2 ? Int(msg[2]) : -1))")
                fflush(stdout)
                letzte[key] = msg
            }
            i += 3
        }
        p = MIDIPacketNext(&p).pointee
    }
}
MIDIPortConnectSource(inPort, src, nil)
print("Vorlauf 10 s …"); fflush(stdout)
RunLoop.main.run(until: Date().addingTimeInterval(10))
print("JETZT: drehen rechts, links, drücken, Hand annähern (30 s)"); fflush(stdout)
RunLoop.main.run(until: Date().addingTimeInterval(30))
print("Zusammenfassung (Nachricht: Anzahl):", anzahl.sorted { $0.key < $1.key })
