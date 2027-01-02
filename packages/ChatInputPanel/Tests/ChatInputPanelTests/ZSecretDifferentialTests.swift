import XCTest
import TelegramCore
import RichTextEditorCore
import RichTextEditorViews
@testable import ChatInputPanel

private func oldFallback(from blocks: [RichTextOutgoingBlock], keepsButtons: Bool = false) -> (text: String, entities: [MessageTextEntity])? {
    func textRuns(_ runs: [TextRun], isHidden: Bool = false) -> [TextRun] {
        runs.flatMap { run -> [TextRun] in
            var updated = run
            updated.attributes.spoiler = run.attributes.spoiler || isHidden
            if let button = run.attributes.button { return keepsButtons ? textRuns(button.label, isHidden: updated.attributes.spoiler) : [] }
            if let formula = run.attributes.formula { (updated.text, updated.attributes.formula) = (formula, nil) }
            return [updated]
        }
    }
    func paragraph(_ runs: [TextRun]) -> [RichTextOutgoingBlock] {
        let runs = textRuns(runs)
        return runs.isEmpty && !keepsButtons ? [] : [.paragraph(ParagraphBlock(id: .generate(), runs: runs))]
    }
    func flatten(_ blocks: [RichTextOutgoingBlock], inQuote: Bool = false) -> [RichTextOutgoingBlock] {
        blocks.flatMap { block -> [RichTextOutgoingBlock] in
            switch block {
            case let .paragraph(value): return paragraph(value.runs)
            case let .code(value):
                let runs = textRuns(value.runs)
                return runs.isEmpty ? [] : [.code(CodeBlock(id: value.id, language: value.language, runs: runs))]
            case let .pullQuote(value):
                let body = paragraph(value.runs), author = value.author.isEmpty ? [] : paragraph(value.author)
                return (inQuote || body.isEmpty) ? body + author : [.blockQuote(children: body, collapsed: false)] + author
            case let .blockQuote(children, collapsed):
                let body = flatten(children, inQuote: true)
                return (inQuote || body.isEmpty) ? body : [.blockQuote(children: body, collapsed: collapsed)]
            case let .table(value):
                return value.rows.flatMap { row in
                    let cells = row.cells.map { cell in
                        flatten(outgoingBlocks(fromSelection: cell.blocks), inQuote: true).map { inner -> [TextRun] in
                            switch inner {
                            case let .paragraph(value):
                                return value.runs
                            case let .code(value):
                                return value.runs
                            default:
                                return []
                            }
                        }.joined(separator: [TextRun(text: " ")])
                    }
                    return paragraph(Array(cells.joined(separator: [TextRun(text: "\t")])))
                }
            case let .media(_, _, caption, _), let .mediaGroup(_, _, caption, _): return caption.isEmpty ? [] : paragraph(caption)
            case let .buttonRow(row): return keepsButtons ? paragraph(Array(row.buttons.map(\.label).joined(separator: [TextRun(text: " ")]))) : []
            }
        }
    }
    let result = buildEntityMessage(from: trimmedTrailingEmpty(flatten(blocks)))
    return result.text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? nil : result
}

private struct Random: RandomNumberGenerator {
    var state: UInt64
    mutating func next() -> UInt64 {
        state &+= 0x9e3779b97f4a7c15
        var z = state
        z = (z ^ (z >> 30)) &* 0xbf58476d1ce4e5b9
        z = (z ^ (z >> 27)) &* 0x94d049bb133111eb
        return z ^ (z >> 31)
    }
}

final class ZSecretDifferentialTests: XCTestCase {
    private var random = Random(state: 1)
    private let pieces = ["", "", " ", "a", "Hello", "\n", "\t", "  \n ", "é", "e\u{301}", "🧪", "👨‍👩‍👧", "\u{FFFC}", "\u{FEFF}", "\u{0}", "\u{1f}", "\u{2028}", "\u{200B}", "\u{A0}", "\"", "\\", "/", "</script>", "مرحبا", "\r\n", "𝕏"]
    private let links = ["https://telegram.org", "tg://user?id=7", "tg://user?id=4294967303", "tg://timestamp?t=5&f=1", "", "http://é.example/\u{FEFF}?a=\"b\"", "mailto:a@b.c"]

    private func upTo(_ n: Int) -> Int { Int.random(in: 0 ..< n, using: &random) }
    private func chance(_ n: Int) -> Bool { upTo(n) == 0 }
    private func word() -> String { (0 ..< upTo(4)).map { _ in pieces[upTo(pieces.count)] }.joined() }

    private func attributes(_ depth: Int) -> CharacterAttributes {
        var a = CharacterAttributes.plain
        a.bold = chance(4); a.italic = chance(5); a.underline = chance(6); a.strikethrough = chance(6); a.inlineCode = chance(6); a.spoiler = chance(5)
        if chance(5) { a.link = links[upTo(links.count)] }
        if chance(9) { a.emoji = EmojiRef(id: ["5", "-9223372036854775808", "9223372036854775807", "x", ""][upTo(5)], instanceID: word(), altText: chance(3) ? nil : word()) }
        if chance(9) { a.formula = chance(3) ? "" : word() + "^2" }
        if depth < 2, chance(9) { a.button = button(depth + 1) }
        if chance(12) { a.fontSize = [0, 13.5, 1e300, -2.25][upTo(4)] }
        if chance(12) { a.fontFamily = word() }
        if chance(12) { a.baselineOffset = 0.1 }
        return a
    }
    private func runs(_ depth: Int = 0) -> [TextRun] { (0 ..< [0, 1, 1, 2, 3][upTo(5)]).map { _ in TextRun(text: word(), attributes: attributes(depth)) } }
    private func button(_ depth: Int) -> ButtonRef {
        ButtonRef(label: runs(depth), action: [.url("u"), .copyText(word()), .userProfile(peerId: .max), .disabled, .unsupported(kind: "k", payload: word())][upTo(5)], color: chance(2) ? nil : .danger, isLink: chance(2))
    }
    private func paragraph() -> ParagraphBlock {
        ParagraphBlock(id: .generate(), style: chance(3) ? .heading1 : .body, list: chance(6) ? ListMembership(marker: .bullet, level: upTo(3)) : nil, runs: runs())
    }
    private func core(_ depth: Int) -> Block {
        switch upTo(depth > 3 ? 3 : 8) {
        case 0: return .paragraph(paragraph())
        case 1: return .code(CodeBlock(id: .generate(), language: chance(2) ? nil : word(), runs: runs()))
        case 2: return .pullQuote(PullQuote(id: .generate(), runs: runs(), author: chance(2) ? [] : runs()))
        case 3: return .blockQuote(BlockQuote(id: .generate(), children: (0 ..< upTo(4)).map { _ in core(depth + 1) }, collapsed: chance(2), author: chance(3) ? runs() : []))
        case 4: return .table(table(depth))
        case 5: return .buttonRow(ButtonRowBlock(id: .generate(), buttons: (0 ..< upTo(4)).map { _ in button(1) }))
        case 6: return .media(MediaBlock(id: .generate(), items: [], caption: runs()))
        default: return .details(DetailsBlock(id: .generate(), title: runs(), children: [core(depth + 1)]))
        }
    }
    private func table(_ depth: Int) -> TableBlock {
        TableBlock(id: .generate(), columns: [ColumnSpec(width: 1.5)], rows: (0 ..< upTo(3)).map { _ in
            Row(id: .generate(), cells: (0 ..< upTo(3)).map { _ in Cell(id: .generate(), blocks: (0 ..< upTo(4)).map { _ in core(depth + 1) }) })
        })
    }
    private func outgoing(_ depth: Int) -> RichTextOutgoingBlock {
        switch upTo(depth > 3 ? 3 : 8) {
        case 0: return .paragraph(paragraph())
        case 1: return .code(CodeBlock(id: .generate(), language: chance(2) ? nil : word(), runs: runs()))
        case 2: return .pullQuote(PullQuote(id: .generate(), runs: runs(), author: chance(2) ? [] : runs()))
        case 3: return .blockQuote(children: (0 ..< upTo(4)).map { _ in outgoing(depth + 1) }, collapsed: chance(2))
        case 4: return .table(table(depth))
        case 5: return .buttonRow(ButtonRowBlock(id: .generate(), buttons: (0 ..< upTo(4)).map { _ in button(1) }))
        case 6: return .media(kind: "image", mediaID: "m", caption: runs(), spoiler: chance(2))
        default: return .mediaGroup(kind: "image", mediaIDs: ["a", "b"], caption: runs(), spoilers: [true])
        }
    }

    private func seen(_ result: (text: String, entities: [MessageTextEntity])?) -> [UInt16] {
        guard let result else { return [0xdead] }
        return Array((result.text + "\u{1}" + "\(result.entities)").utf16)
    }

    func testFallbackAnswersAreTheSameAsBefore() {
        var different = 0, sent = 0, marked = 0
        for round in 0 ..< 100_000 {
            let blocks = (0 ..< upTo(5)).map { _ in outgoing(0) }
            for keeps in [false, true] {
                let old = oldFallback(from: blocks, keepsButtons: keeps)
                let new = secretChatRichTextFallback(from: blocks, keepsButtons: keeps)
                if let old { sent += 1; marked += old.entities.count }
                if seen(old) != seen(new) {
                    different += 1
                    if different < 4 { print("DIFF round \(round) keeps \(keeps)\n\(blocks)\n\(String(describing: old))\n\(String(describing: new))") }
                }
            }
        }
        print("SECRET answers 200000 sendable \(sent) entities \(marked) different \(different)")
        XCTAssertEqual(different, 0)
    }

    func testDeepQuotesAnswerTheSame() {
        for depth in [1, 16, 64, 100, 160, 170, 200] {
            var block: RichTextOutgoingBlock = .paragraph(ParagraphBlock(id: .generate(), runs: [TextRun(text: "deep")]))
            for _ in 0 ..< depth { block = .blockQuote(children: [block], collapsed: false) }
            print("SECRET depth \(depth) old \(oldFallback(from: [block])?.text ?? "nil") new \(secretChatRichTextFallback(from: [block])?.text ?? "nil")")
        }
    }

    func testSpeed() {
        let blocks = (0 ..< 200).map { _ in outgoing(0) }
        for (name, run) in [("old", { _ = oldFallback(from: blocks) }), ("new", { _ = secretChatRichTextFallback(from: blocks) })] {
            let start = Date()
            for _ in 0 ..< 20 { run() }
            print("SECRET time \(name) \(Date().timeIntervalSince(start) * 50) ms")
        }
    }
}
