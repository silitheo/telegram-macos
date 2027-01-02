import XCTest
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
}
