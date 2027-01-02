import XCTest
import ChatCore
@testable import ChatUI

extension ChatHistoryMediaModeTests {
    func testProbeRelease() throws {
        for count in [Int32(1), 30, 400] {
            let chat = try openAnna(count)
            weak var controller = chat.chat
            weak var interaction = chat.chat.chatInteraction
            weak var view = chat.chat.genericView
            weak var history = chat.history
            weak var item = chat.history.item(at: 0) as AnyObject
            chat.close()
            _ = chat.reach(within: 20) { interaction == nil }
            print("PROBE \(count) controller=\(controller != nil) interaction=\(interaction != nil) view=\(view != nil) history=\(history != nil) item=\(item != nil)")
        }
    }

    func testProbeScroll() throws {
        let chat = try openAnna(45)
        func trace(_ label: String) {
            var seen: [String] = []
            let start = ProcessInfo.processInfo.systemUptime
            var next = 0.0
            chat.reach(within: 2) {
                let t = ProcessInfo.processInfo.systemUptime - start
                if t >= next {
                    next += 0.1
                    seen.append("\(Int(t * 1000))ms=\(Int(chat.distanceToNewest))/\(ChatHistoryPositionBridge.highlightStarts)/\(chat.list.shownScroll(in: "history.rows")?.jumps == true)")
                }
                return false
            }
            print("PROBE \(label) \(seen.joined(separator: " "))")
        }
        chat.scrollAndSettle(by: -100_000)
        chat.history.scrollPage(up: true)
        trace("page")
        chat.scrollAndSettle(by: -100_000)
        print("PROBE lit before jump \(ChatHistoryPositionBridge.highlightStarts)")
        chat.jump(to: 20, in: anna)
        trace("jump")
    }
}
