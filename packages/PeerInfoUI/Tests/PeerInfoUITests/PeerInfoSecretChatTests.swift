import InputDataUI
import LoomTelegram
import LoomUI
import Postbox
import SwiftSignalKit
import TelegramCore
import UITestSupport
import XCTest
@testable import PeerInfoUI

final class PeerInfoSecretChatTests: XCTestCase {
    func testASecretChatThatNeedsPremiumSaysSo() throws {
        UITestBootstrap.install()
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: folder) }
        let account = try OfflineAccount.open(at: folder.path).account
        let window = Window(contentRect: .zero, styleMask: [], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        let me = testUser(id: account.peerId.id._internalGetInt64Value())
        let other = testUser(id: 7, firstName: "Alice", flags: [.requirePremium])
        let stored = expectation(description: "stored")
        let write = account.postbox.transaction { transaction in
            transaction.updatePeersInternal([me, other]) { _, updated in updated }
            transaction.updatePeerCachedData(peerIds: [other.id]) { _, _ in CachedUserData().withUpdatedFlags([.premiumRequired]) }
        }.start(completed: { stored.fulfill() })
        defer { write.dispose() }
        wait(for: [stored], timeout: 5)

        let present = LoomToast.presentProvider
        defer { LoomToast.presentProvider = present }
        let shown = expectation(description: "The refusal is said")
        var said: [String] = []
        LoomToast.presentProvider = { request, _ in
            said.append(request.text)
            shown.fulfill()
            return request.closed
        }
        let arguments = testUserArgs(context: EntryTestContext(window: window, account: account), peerId: other.id)
        arguments.startSecretChat()
        wait(for: [shown], timeout: 5)
        XCTAssertEqual(said, [L.chat.secretChatPremiumRequired(other.compactDisplayTitle)])
    }
}
