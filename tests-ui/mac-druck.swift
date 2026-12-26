// Druckt eine Ansicht mit der Webansicht des Mac in eine PDF-Datei, so wie es das Programm im Druckdialog tut.
// Aufruf: mac-druck <Adresse> <JavaScript, das die Ansicht öffnet> <Ziel.pdf>
// Das Papierformat kommt wie im Programm aus der Ansicht (st.paper). Endet mit Fehler, wenn Blätter und PDF-Seiten
// nicht zusammenpassen oder eine Seite leer ist.
import AppKit
import PDFKit
import WebKit
let a = CommandLine.arguments
final class Druck: NSObject, WKNavigationDelegate {
  let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 1280, height: 745), styleMask: [.titled], backing: .buffered, defer: false)
  let web: WKWebView = {
    let c = WKWebViewConfiguration()
    c.websiteDataStore = .nonPersistent()
    return WKWebView(frame: NSRect(x: 0, y: 0, width: 1280, height: 745), configuration: c)
  }()
  var soll = 0
  func start() {
    window.contentView = web
    web.navigationDelegate = self
    web.load(URLRequest(url: URL(string: a[1])!))
  }
  func webView(_ w: WKWebView, didFinish n: WKNavigation!) {
    DispatchQueue.main.asyncAfter(deadline: .now() + 1.5) {
      let js = "\(a[2]); await new Promise((r) => setTimeout(r, 300)); return [document.querySelectorAll('.slot').length, ...st.paper]"
      w.callAsyncJavaScript(js, arguments: [:], in: nil, in: .page) { r in
        guard case .success(let n) = r else { print("Fehler: \(r)"); exit(2) }
        let v = (n as! [NSNumber]).map(\.doubleValue)
        self.soll = Int(v[0])
        self.drucken(v[1], v[2])
      }
    }
  }
  func drucken(_ breite: Double, _ hoehe: Double) {
    let info = NSPrintInfo()
    info.paperSize = NSSize(width: breite * 72 / 25.4, height: hoehe * 72 / 25.4)
    info.topMargin = 0; info.bottomMargin = 0; info.leftMargin = 0; info.rightMargin = 0
    info.jobDisposition = .save
    info.dictionary()[NSPrintInfo.AttributeKey.jobSavingURL] = URL(fileURLWithPath: a[3])
    let op = web.printOperation(with: info)
    op.showsPrintPanel = false
    op.showsProgressPanel = false
    op.view?.frame = web.bounds
    op.runModal(for: window, delegate: self, didRun: #selector(fertig(_:ok:ctx:)), contextInfo: nil)
  }
  @objc func fertig(_ op: NSPrintOperation, ok: Bool, ctx: UnsafeMutableRawPointer?) {
    guard ok, let d = PDFDocument(url: URL(fileURLWithPath: a[3])), d.pageCount > 0 else { print("Druck fehlgeschlagen"); exit(1) }
    let zeichen = (0..<d.pageCount).map { d.page(at: $0)!.string?.count ?? 0 }, b = d.page(at: 0)!.bounds(for: .mediaBox)
    print("\(soll) Blätter, \(d.pageCount) PDF-Seiten, \(Int((b.width * 25.4 / 72).rounded())) x \(Int((b.height * 25.4 / 72).rounded())) mm, Zeichen je Seite mindestens \(zeichen.min()!)")
    exit(soll == d.pageCount && zeichen.min()! > 0 ? 0 : 4)
  }
}
NSApplication.shared.setActivationPolicy(.prohibited)
let d = Druck()
d.start()
DispatchQueue.main.asyncAfter(deadline: .now() + 40) { print("Zeit abgelaufen"); exit(3) }
NSApplication.shared.run()
