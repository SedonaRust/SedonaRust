import java.io.*;
import java.nio.charset.StandardCharsets;
import java.util.*;
import java.util.zip.*;
import sedona.util.*;

/**
 * Differential test data for the fixes made after the audit of the sedona core port:
 * Abstime on the JDK's hybrid Julian/Gregorian calendar, Properties with escaped surrogate
 * pairs, and java.util.zip's ZipInputStream / ZipFile checks (entry CRC and sizes, strict
 * UTF-8 entry names).  Runs the ORIGINAL classes from sedona.jar and the JDK.
 *
 * usage (see tests/audit_differential.rs):
 *   javac -nowarn -cp reference/sedona/lib/sedona.jar -d /tmp/gen crates/sedona/tests/java/GenAudit.java
 *   java -Duser.timezone=UTC -cp reference/sedona/lib/sedona.jar:/tmp/gen GenAudit crates/sedona/tests/data/core_audit.txt
 *
 * Output: one case per line, "kind TAB input TAB result".
 */
public class GenAudit
{
  static PrintWriter out;

  static String hex(byte[] b)
  {
    StringBuilder s = new StringBuilder();
    for (byte x : b) s.append(String.format("%02x", x & 0xff));
    return s.toString();
  }

  static String units(String s)
  {
    StringBuilder b = new StringBuilder();
    for (int i=0; i<s.length(); ++i) b.append(String.format("%04x", (int)s.charAt(i)));
    return b.toString();
  }

  static void line(String kind, String input, String result)
  {
    out.println(kind + "\t" + input + "\t" + result);
  }

  // Abstime

  static void parse(String s)
  {
    String r;
    try { r = String.valueOf(Abstime.parse(s).getMillis()); }
    catch (Throwable t) { r = t.toString(); }
    line("abstime_parse", s, r);
  }

  static void fields(long millis)
  {
    Abstime a = Abstime.make(millis);
    line("abstime_fields", String.valueOf(millis),
      a.getYear() + " " + a.getMonth() + " " + a.getDay() + " " + a.getHour() + " " + a.getMinute() + " " +
      a.getSecond() + " " + a.getMillisecond() + " " + a.getWeekday() + " " + a.encode());
  }

  // Properties

  static void props(String text)
  {
    String r;
    try
    {
      Properties p = new Properties();
      p.load(new ByteArrayInputStream(text.getBytes(StandardCharsets.ISO_8859_1)));
      StringBuilder b = new StringBuilder();
      for (String k : new TreeSet<String>(p.stringPropertyNames()))
        b.append(units(k)).append('=').append(units(p.getProperty(k))).append(';');
      r = b.toString();
    }
    catch (Throwable t) { r = t.toString(); }
    line("props", hex(text.getBytes(StandardCharsets.ISO_8859_1)), r);
  }

  // zip

  static String zis(byte[] b)
  {
    try
    {
      ZipInputStream in = new ZipInputStream(new ByteArrayInputStream(b));
      StringBuilder s = new StringBuilder();
      ZipEntry e;
      while ((e = in.getNextEntry()) != null)
      {
        ByteArrayOutputStream o = new ByteArrayOutputStream();
        byte[] buf = new byte[4096]; int n;
        while ((n = in.read(buf)) >= 0) o.write(buf, 0, n);
        s.append(units(e.getName())).append(':').append(hex(o.toByteArray())).append(';');
      }
      return "ok " + s;
    }
    catch (Throwable t) { return t.toString(); }
  }

  static String zf(byte[] b) throws Exception
  {
    File f = File.createTempFile("genaudit", ".zip");
    try
    {
      FileOutputStream fo = new FileOutputStream(f); fo.write(b); fo.close();
      ZipFile z = new ZipFile(f);
      StringBuilder s = new StringBuilder();
      for (Enumeration<? extends ZipEntry> en = z.entries(); en.hasMoreElements();)
      {
        ZipEntry e = en.nextElement();
        InputStream in = z.getInputStream(e);
        ByteArrayOutputStream o = new ByteArrayOutputStream();
        byte[] buf = new byte[4096]; int n;
        while ((n = in.read(buf)) >= 0) o.write(buf, 0, n);
        s.append(units(e.getName())).append(':').append(hex(o.toByteArray())).append(';');
      }
      z.close();
      return "ok " + s;
    }
    catch (Throwable t) { return t.toString(); }
    finally { f.delete(); }
  }

  static void zip(byte[] b) throws Exception
  {
    line("zis", hex(b), zis(b));
    line("zf", hex(b), zf(b));
  }

  static byte[] mk(String name, byte[] content, boolean deflate) throws Exception
  {
    ByteArrayOutputStream bo = new ByteArrayOutputStream();
    ZipOutputStream z = new ZipOutputStream(bo);
    ZipEntry e = new ZipEntry(name);
    if (!deflate)
    {
      e.setMethod(ZipEntry.STORED); e.setSize(content.length);
      CRC32 c = new CRC32(); c.update(content); e.setCrc(c.getValue());
    }
    z.putNextEntry(e); z.write(content); z.closeEntry(); z.close();
    return bo.toByteArray();
  }

  static int find(byte[] b, int sig)
  {
    for (int i = 0; i + 4 <= b.length; i++)
    {
      int v = (b[i]&0xff) | (b[i+1]&0xff)<<8 | (b[i+2]&0xff)<<16 | (b[i+3]&0xff)<<24;
      if (v == sig) return i;
    }
    return -1;
  }

  /** A single stored entry with a raw (possibly malformed) name, local header only. */
  static byte[] rawName(byte[] name)
  {
    ByteArrayOutputStream o = new ByteArrayOutputStream();
    byte[] h = new byte[30];
    h[0] = 0x50; h[1] = 0x4b; h[2] = 3; h[3] = 4; h[4] = 20;
    h[26] = (byte)name.length;
    o.write(h, 0, 30);
    o.write(name, 0, name.length);
    return o.toByteArray();
  }

  public static void main(String[] args) throws Exception
  {
    out = new PrintWriter(new OutputStreamWriter(new FileOutputStream(args[0]), "UTF-8"));

    // Abstime.parse around and before the Julian/Gregorian cutover
    String[] dates = {
      "1970-01-01T00:00:00Z", "2000-02-29T12:34:56.789Z", "1582-10-15T00:00:00Z", "1582-10-14T23:59:59.999Z",
      "1582-10-10T12:00:00Z", "1582-10-05T00:00:00Z", "1582-10-04T23:59:59.999Z", "1582-10-04T24:00:00Z",
      "1582-09-45T00:00:00Z", "1582-11-00T00:00:00Z", "1582-10-14T24:00:00Z", "1582-10-15T-1:00:00Z",
      "1583-00-01T00:00:00Z", "1581-13-20T00:00:00Z", "1582-13-01T00:00:00Z",
      "1500-02-29T00:00:00Z", "1500-03-01T00:00:00Z", "1400-02-29T10:00:00+05:00", "1000-01-01T00:00:00Z",
      "0001-01-01T00:00:00Z", "0000-01-01T00:00:00Z", "0000-12-31T23:59:59Z", "/999-01-01T00:00:00Z",
      "0100-02-29T00:00:00Z", "1600-02-29T00:00:00Z", "1700-02-29T00:00:00Z", "9999-12-31T23:59:59.999-12:00",
      "1582-10-04T23:00:00-02:00", "1582-10-15T01:00:00+02:00",
    };
    for (String d : dates) parse(d);
    Random rnd = new Random(1582);
    for (int i=0; i<200; ++i)
    {
      int y = rnd.nextInt(2400);
      String d = String.format("%04d-%02d-%02dT%02d:%02d:%02d.%03dZ", y, 1 + rnd.nextInt(12), 1 + rnd.nextInt(31),
        rnd.nextInt(24), rnd.nextInt(60), rnd.nextInt(60), rnd.nextInt(1000));
      parse(d);
    }

    // Abstime fields
    long[] millis = { 0L, -12219292800000L, -12219292800001L, -12219292799999L, -12220156800000L,
      -30610224000000L, -62135596800000L, -62135596800001L, -62167219200000L, -62198755200000L,
      -100000000000000L, 253402300799999L, 951827696789L, -1L };
    for (long m : millis) fields(m);
    for (int i=0; i<200; ++i) fields((long)(rnd.nextDouble() * 1.4e14) - 70000000000000L);

    // Properties with escaped surrogates
    String[] ps = {
      "k=\\ud83d\\ude00", "k=\\ud83dx", "k=\\ude00\\ud83d", "\\ud83d\\ude00=v", "k=a\\u00e9\\uD83D\\uDE00b",
      "k=\\ud83d", "k=\\ud83d\\", "k=\\ud83d\\\n  \\ude00",
    };
    for (String p : ps) props(p);

    // ZipInputStream entry names: random short byte strings, mostly not ASCII
    for (int i=0; i<300; ++i)
    {
      int n = 1 + rnd.nextInt(6);
      byte[] name = new byte[n];
      for (int j=0; j<n; ++j)
      {
        int k = rnd.nextInt(10);
        name[j] = (byte)(k < 2 ? 0x41 + rnd.nextInt(26) : k < 5 ? 0x80 + rnd.nextInt(0x40) : 0xc0 + rnd.nextInt(0x40));
      }
      line("zipname", hex(name), zis(rawName(name)));
    }

    // whole archives: sound, and damaged in the ways the JDK checks
    byte[] content = "hello hello hello hello world".getBytes();
    byte[] d = mk("a.txt", content, true);
    byte[] s = mk("a.txt", content, false);
    zip(d);
    zip(s);
    int ext = find(d, 0x08074b50);
    int cenD = find(d, 0x02014b50);
    int cenS = find(s, 0x02014b50);
    byte[] x;
    x = d.clone(); x[ext+4] ^= 1; zip(x);                 // descriptor crc
    x = d.clone(); x[ext+8] ^= 1; zip(x);                 // descriptor compressed size
    x = d.clone(); x[ext+12] ^= 1; zip(x);                // descriptor size
    x = d.clone(); x[cenD+16] ^= 1; zip(x);               // CEN crc (only ZipFile reads it; unchecked)
    x = d.clone(); x[cenD+24] ^= 1; zip(x);               // CEN size
    x = s.clone(); x[14] ^= 1; zip(x);                    // stored LOC crc
    x = s.clone(); x[cenS+16] ^= 1; zip(x);               // stored CEN crc
    x = s.clone(); x[22] = 3; zip(x);                     // stored LOC size smaller
    x = s.clone(); x[6] |= 8; zip(x);                     // stored with EXT descriptor
    x = s.clone(); x[8] = 99; zip(x);                     // bad method
    x = d.clone(); x[6] |= 1; zip(x);                     // encrypted
    x = Arrays.copyOf(d, 36); line("zis", hex(x), zis(x)); // truncated deflate data
    x = Arrays.copyOf(s, 40); line("zis", hex(x), zis(x)); // truncated stored data
    x = Arrays.copyOf(d, 32); line("zis", hex(x), zis(x)); // truncated name
    x = Arrays.copyOf(d, ext + 6); line("zis", hex(x), zis(x)); // truncated descriptor
    x = d.clone(); x[cenD+46] = (byte)0xff; zip(x);       // bad CEN name
    out.close();
  }
}
