// Calls a function of a page in the system WebKit, the engine of the app on macOS: the function gets
// the text of the input file, and the string it returns goes in the output file.
//   webkit <folder with index.html> <function> <input> <output>
import AppKit
import WebKit

final class Runner: NSObject, WKNavigationDelegate {
  let function: String
  let input: String
  let output: String

  init(function: String, input: String, output: String) {
    self.function = function
    self.input = input
    self.output = output
  }

  func fail(_ message: String) -> Never {
    FileHandle.standardError.write(Data("\(message)\n".utf8))
    exit(1)
  }

  func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
    guard let text = try? String(contentsOfFile: input, encoding: .utf8) else { fail("cannot read \(input)") }
    webView.callAsyncJavaScript("return globalThis[name](text)", arguments: ["name": function, "text": text], in: nil, in: .page) { result in
      switch result {
      case .success(let value):
        guard let text = value as? String else { self.fail("the page did not return a string") }
        do { try text.write(toFile: self.output, atomically: true, encoding: .utf8) } catch { self.fail("\(error)") }
        exit(0)
      case .failure(let error):
        self.fail("\(error)")
      }
    }
  }

  func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
    fail("\(error)")
  }
}

guard CommandLine.arguments.count == 5 else {
  FileHandle.standardError.write(Data("usage: webkit <folder> <function> <input> <output>\n".utf8))
  exit(2)
}
let folder = URL(fileURLWithPath: CommandLine.arguments[1], isDirectory: true)
let app = NSApplication.shared
app.setActivationPolicy(.prohibited)
let webView = WKWebView(frame: NSRect(x: 0, y: 0, width: 800, height: 600))
let runner = Runner(
  function: CommandLine.arguments[2], input: CommandLine.arguments[3], output: CommandLine.arguments[4])
webView.navigationDelegate = runner
webView.loadFileURL(folder.appendingPathComponent("index.html"), allowingReadAccessTo: folder)
app.run()
