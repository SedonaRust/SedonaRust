//
// Differential data generator for Tokenizer.readFile(Location, InputStream): how the
// original decodes UTF-8 source bytes (BufferedReader over InputStreamReader(UTF-8), i.e.
// Java's UTF_8 decoder with its own malformed-input replacement lengths).
//
// Usage (from the repository root, Java 21):
//
//   javac -cp reference/sedona/lib/sedonac.jar:reference/sedona/lib/sedona.jar \
//         -d /tmp/genutf8 crates/sedonac/tests/java/GenUtf8.java
//   java -cp reference/sedona/lib/sedonac.jar:reference/sedona/lib/sedona.jar:/tmp/genutf8 \
//        GenUtf8 crates/sedonac/tests/data/parser/utf8.txt
//
// Output: one line per case, "<input bytes hex> <decoded UTF-16 units hex, 4 digits each>"
// ("-" for an empty side).  Read by tests/tokenizer_test.rs.
//

import java.io.*;
import java.util.*;
import sedonac.Location;
import sedonac.parser.Tokenizer;

public class GenUtf8
{
  public static void main(String[] args) throws Exception
  {
    List<byte[]> cases = new ArrayList<>();
    String[] fixed = {
      "", "41", "c2a9", "e282ac", "f09f9880",
      "eda080", "eda0", "ed", "edbfbf", "eda080edb080",
      "f4908080", "f48fbfbf", "f5808080", "f6", "f7bfbfbf", "f8", "fc", "fe", "ff",
      "c0", "c080", "c1bf", "c2", "c241", "df", "e0", "e080", "e08080", "e09f80", "e0a080",
      "e0a0", "e041", "e08041", "e1", "e180", "e18041", "e1804141",
      "f0", "f080", "f08080", "f0808080", "f08f8080", "f0908080", "f09080", "f090",
      "f0904141", "f0909041", "f4", "f480", "f49080", "f48080", "f4808041", "f1", "f18080",
      "80", "bf", "8080", "41ed41", "22eda08022", "2020537472207320203d2022 61eda08062 22 23",
    };
    for (String h : fixed) cases.add(hex(h.replace(" ", "")));
    Random r = new Random(0x5ed0a);
    int[] interesting = { 0x00, 0x0a, 0x41, 0x7f, 0x80, 0x8f, 0x90, 0x9f, 0xa0, 0xbf, 0xc0,
      0xc1, 0xc2, 0xdf, 0xe0, 0xe1, 0xec, 0xed, 0xee, 0xef, 0xf0, 0xf1, 0xf3, 0xf4, 0xf5,
      0xf7, 0xf8, 0xfb, 0xfc, 0xfd, 0xfe, 0xff };
    for (int i = 0; i < 4000; ++i)
    {
      int n = 1 + r.nextInt(12);
      byte[] b = new byte[n];
      for (int j = 0; j < n; ++j)
        b[j] = (byte)(r.nextInt(4) == 0 ? r.nextInt(256) : interesting[r.nextInt(interesting.length)]);
      cases.add(b);
    }
    // long inputs: malformed and multi-byte sequences across the 8192-byte read chunks
    for (int i = 0; i < 3; ++i)
    {
      int n = 8180 + r.nextInt(30) + (i == 2 ? 8192 : 0);
      byte[] b = new byte[n];
      for (int j = 0; j < n; ++j)
        b[j] = (byte)(r.nextInt(3) == 0 ? interesting[r.nextInt(interesting.length)] : 0x61);
      cases.add(b);
    }

    try (PrintWriter out = new PrintWriter(new OutputStreamWriter(new FileOutputStream(args[0]), "UTF-8")))
    {
      for (byte[] b : cases)
      {
        char[] c = Tokenizer.readFile(new Location("x"), new ByteArrayInputStream(b));
        StringBuilder s = new StringBuilder();
        for (byte x : b) s.append(String.format("%02x", x & 0xff));
        if (b.length == 0) s.append('-');
        s.append(' ');
        for (char x : c) s.append(String.format("%04x", (int)x));
        if (c.length == 0) s.append('-');
        out.print(s);
        out.print('\n');
      }
    }
  }

  static byte[] hex(String h)
  {
    byte[] b = new byte[h.length() / 2];
    for (int i = 0; i < b.length; ++i)
      b[i] = (byte)Integer.parseInt(h.substring(2*i, 2*i+2), 16);
    return b;
  }
}
