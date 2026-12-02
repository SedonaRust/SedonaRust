//
// Starts the ORIGINAL sedona.web.WebServer on the port given as the only argument (its
// main() always uses port 80).  Used by tests/web_server_diff.rs, which runs this and the
// Rust port (examples/web_server.rs) side by side and compares their responses.
//

import sedona.web.WebServer;

public class WebServerDriver
{
  public static void main(String[] args) throws Exception
  {
    WebServer ws = new WebServer();
    ws.port = Integer.parseInt(args[0]);
    ws.start();
    Thread.sleep(Long.MAX_VALUE);
  }
}
