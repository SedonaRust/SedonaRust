import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;
import java.util.zip.*;
import sedona.*;
import sedona.kit.*;
import sedona.manifest.*;
import sedona.platform.*;
import sedona.util.*;
import sedona.xml.*;

/**
 * Differential test data generator for the Rust port of the sedona core: package sedona
 * (Value, Facets, Depend, KitPart, Schema, Kit, Type, Slot, Component, Link), sedona.manifest,
 * sedona.kit and sedona.platform.  Runs the ORIGINAL classes from sedona.jar and records
 * their behaviour.
 *
 * usage (see tests/core_differential.rs for the full command):
 *   java -Duser.timezone=UTC -Dsedona.home=<fixtureHome> -cp sedona.jar:. GenCore <repoRoot> <outDir>
 *
 * The fixture home is created by this program (it must not exist yet or be empty); the Rust
 * test builds the same fixture.
 */
public class GenCore
{
  static final String NULL = "~null~";

  static String esc(String s)
  {
    if (s == null) return NULL;
    StringBuilder b = new StringBuilder();
    for (int i=0; i<s.length(); ++i)
    {
      char c = s.charAt(i);
      if (c == '\\') b.append("\\\\");
      else if (c == '\n') b.append("\\n");
      else if (c == '\t') b.append("\\t");
      else if (c == '\r') b.append("\\r");
      else if (c < 0x20 || c > 0x7e) b.append(String.format("\\u%04x", (int)c));
      else b.append(c);
    }
    return b.toString();
  }

  static String hex(byte[] b) { return hex(b, b.length); }
  static String hex(byte[] b, int n)
  {
    StringBuilder s = new StringBuilder();
    for (int i=0; i<n; ++i) s.append(String.format("%02x", b[i] & 0xff));
    return s.toString();
  }
  static String hex(Buf b) { return hex(b.bytes, b.size); }

  static byte[] unhex(String s)
  {
    byte[] b = new byte[s.length()/2];
    for (int i=0; i<b.length; ++i) b[i] = (byte)Integer.parseInt(s.substring(i*2, i*2+2), 16);
    return b;
  }

  interface Call { String run() throws Exception; }

  /** The canonical path of the fixture home, replaced by {HOME} in recorded results. */
  static String HOME;

  static String home(String s)
  {
    return s == null || HOME == null ? s : s.replace(HOME, "{HOME}");
  }

  /** "=" + result or "!" + exception toString */
  static String res(Call c)
  {
    try { return "=" + esc(home(c.run())); }
    catch (Throwable e) { return "!" + esc(home(e.toString())); }
  }

  static String crc(byte[] b)
  {
    CRC32 c = new CRC32();
    c.update(b);
    return Integer.toHexString((int)c.getValue());
  }

  static PrintWriter open(File outDir, String name) throws Exception
  {
    return new PrintWriter(new OutputStreamWriter(new FileOutputStream(new File(outDir, name)), StandardCharsets.UTF_8));
  }

  static String bin(Value v)
  {
    Buf b = new Buf();
    v.encodeBinary(b);
    return hex(b);
  }

//////////////////////////////////////////////////////////////////////////
// Values
//////////////////////////////////////////////////////////////////////////

  static final int[] TYPE_IDS = { 1, 2, 3, 4, 5, 6, 7, 8, 101 };

  /** Build a value from the spec the Rust test also understands. */
  static Value make(int typeId, String spec)
  {
    switch (typeId)
    {
      case 1: return spec.equals("n") ? Bool.NULL : Bool.make(spec.equals("t"));
      case 2: return sedona.Byte.make(Integer.parseInt(spec));
      case 3: return sedona.Short.make(Integer.parseInt(spec));
      case 4: return Int.make(Integer.parseInt(spec));
      case 5: return sedona.Long.make(java.lang.Long.parseLong(spec));
      case 6: return sedona.Float.make(java.lang.Float.intBitsToFloat((int)java.lang.Long.parseLong(spec, 16)));
      case 7: return sedona.Double.make(java.lang.Double.longBitsToDouble(java.lang.Long.parseUnsignedLong(spec, 16)));
      case 8: return new Buf(unhex(spec));
      case 101: return Str.make(unesc(spec));
    }
    throw new IllegalStateException();
  }

  static String unesc(String s)
  {
    StringBuilder b = new StringBuilder();
    for (int i=0; i<s.length(); ++i)
    {
      char c = s.charAt(i);
      if (c != '\\') { b.append(c); continue; }
      c = s.charAt(++i);
      if (c == '\\') b.append('\\');
      else if (c == 'n') b.append('\n');
      else if (c == 't') b.append('\t');
      else if (c == 'r') b.append('\r');
      else { b.append((char)Integer.parseInt(s.substring(i+1, i+5), 16)); i += 4; }
    }
    return b.toString();
  }

  static List<String> specs(int typeId, Random r)
  {
    List<String> a = new ArrayList<String>();
    switch (typeId)
    {
      case 1: a.add("t"); a.add("f"); a.add("n"); break;
      case 2: for (int i=0; i<256; ++i) a.add(""+i); break;
      case 3:
        for (int i=0; i<=260; ++i) a.add(""+i);
        a.add("65535"); a.add("65534"); a.add("32767"); a.add("32768");
        for (int i=0; i<100; ++i) a.add(""+r.nextInt(65536));
        break;
      case 4:
        for (int i=-20; i<=260; ++i) a.add(""+i);
        a.add(""+Integer.MAX_VALUE); a.add(""+Integer.MIN_VALUE);
        for (int i=0; i<200; ++i) a.add(""+r.nextInt());
        break;
      case 5:
        for (int i=-20; i<=260; ++i) a.add(""+i);
        a.add(""+java.lang.Long.MAX_VALUE); a.add(""+java.lang.Long.MIN_VALUE);
        a.add("4294967296"); a.add("-4294967296");
        for (int i=0; i<200; ++i) a.add(""+r.nextLong());
        for (int i=0; i<50; ++i) a.add(""+(long)r.nextInt());
        break;
      case 6:
      {
        float[] f = { 0f, -0f, 1f, -1f, 0.1f, 1.5f, 100f, 1e7f, 1e-3f, 9.999999e6f, 1.0E10f, 3.4028235E38f, 1.4E-45f,
          java.lang.Float.NaN, java.lang.Float.POSITIVE_INFINITY, java.lang.Float.NEGATIVE_INFINITY, 72f, 98.6f, 0.001f, 123456.79f };
        for (int i=0; i<f.length; ++i) a.add(Integer.toHexString(java.lang.Float.floatToRawIntBits(f[i])));
        a.add("7fc00001"); a.add("ffc00000"); a.add("7f800001");  // other NaNs
        for (int i=0; i<300; ++i) a.add(Integer.toHexString(r.nextInt()));
        for (int i=0; i<100; ++i) a.add(Integer.toHexString(java.lang.Float.floatToRawIntBits((r.nextInt(200000)-100000)/100f)));
        break;
      }
      case 7:
      {
        double[] d = { 0d, -0d, 1d, -1d, 0.1d, 1.5d, 100d, 1e7d, 1e-3d, 1.0E10d, java.lang.Double.MAX_VALUE, java.lang.Double.MIN_VALUE,
          java.lang.Double.NaN, java.lang.Double.POSITIVE_INFINITY, java.lang.Double.NEGATIVE_INFINITY, 72d, 98.6d, 0.001d, 123456.789d };
        for (int i=0; i<d.length; ++i) a.add(java.lang.Long.toHexString(java.lang.Double.doubleToRawLongBits(d[i])));
        a.add("7ff8000000000001"); a.add("fff8000000000000"); a.add("7ff0000000000001");
        for (int i=0; i<300; ++i) a.add(java.lang.Long.toHexString(r.nextLong()));
        for (int i=0; i<100; ++i) a.add(java.lang.Long.toHexString(java.lang.Double.doubleToRawLongBits((r.nextInt(2000000)-1000000)/1000d)));
        break;
      }
      case 8:
        a.add("");
        for (int i=0; i<300; ++i)
        {
          byte[] b = new byte[i < 40 ? i : r.nextInt(400)];
          r.nextBytes(b);
          a.add(hex(b));
        }
        break;
      case 101:
      {
        String[] s = { "", "a", "hello", "hello world", "a\\b", "say \"hi\"", "$dollar", "tab\there", "line\nfeed", "cr\rhere",
          "nul\u0000here", "bell\u0007", "esc\u001b[0m", "été", "€ uro", "中文", "😀 smile", "del\u007f", "x\u0080y", "ÿ",
          "0x[00]", "true", "null", " lead", "trail ", "a=b&c<d>e'f", "back\\\\slash", "\\", "\"", "$" };
        for (int i=0; i<s.length; ++i) a.add(esc(s[i]));
        String alpha = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789 _-.,:;/\\\"$'<>&\t\n";
        for (int i=0; i<250; ++i)
        {
          StringBuilder b = new StringBuilder();
          int n = r.nextInt(40);
          for (int j=0; j<n; ++j) b.append(alpha.charAt(r.nextInt(alpha.length())));
          a.add(esc(b.toString()));
        }
        for (int i=0; i<40; ++i)
        {
          StringBuilder b = new StringBuilder();
          int n = 1 + r.nextInt(10);
          for (int j=0; j<n; ++j) b.append((char)(0x20 + r.nextInt(0x2ff)));
          a.add(esc(b.toString()));
        }
        break;
      }
    }
    return a;
  }

  static void values(File outDir) throws Exception
  {
    PrintWriter out = open(outDir, "core_values.txt");
    Random r = new Random(20261201L);
    List<int[]> made = new ArrayList<int[]>();
    List<String> madeSpecs = new ArrayList<String>();
    for (int t=0; t<TYPE_IDS.length; ++t)
    {
      final int typeId = TYPE_IDS[t];
      List<String> specs = specs(typeId, r);
      for (int i=0; i<specs.size(); ++i)
      {
        final String spec = specs.get(i);
        final Value v = make(typeId, spec);
        if (i < 12) { made.add(new int[] { typeId }); madeSpecs.add(spec); }
        // V type spec typeId encodeString binary toCode hashCode isNull toString decodeString(encodeString) decodeBinary(binary)
        out.println("V\t" + typeId + "\t" + spec + "\t" + v.typeId()
          + "\t" + res(new Call() { public String run() { return v.encodeString(); } })
          + "\t" + bin(v)
          + "\t" + res(new Call() { public String run() { return v.toCode(); } })
          + "\t" + v.hashCode() + "\t" + v.isNull()
          + "\t" + res(new Call() { public String run() { return v.toString(); } })
          + "\t" + res(new Call() { public String run() { Value x = v.decodeString(v.encodeString()); return x.equals(v) + ":" + bin(x); } })
          + "\t" + res(new Call() { public String run() throws Exception { Buf b = new Buf(); v.encodeBinary(b); b.seek(0); Value x = v.decodeBinary(b); return x.equals(v) + ":" + bin(x) + ":" + b.pos; } }));
      }
    }

    // equality across a sample
    for (int i=0; i<made.size(); ++i)
      for (int j=0; j<made.size(); ++j)
      {
        Value a = make(made.get(i)[0], madeSpecs.get(i));
        Value b = make(made.get(j)[0], madeSpecs.get(j));
        if (a.equals(b) || made.get(i)[0] == made.get(j)[0] && (i+j) % 3 == 0)
          out.println("Q\t" + made.get(i)[0] + "\t" + madeSpecs.get(i) + "\t" + made.get(j)[0] + "\t" + madeSpecs.get(j) + "\t" + a.equals(b));
      }

    // decodeString
    String[] ins = { "", " ", "true", "false", "null", "nullbool", "nullfloat", "TRUE", "True", "1", "0", "-0", "+0", "+5", "-5", "5 ", " 5",
      "255", "256", "-1", "65535", "65536", "007", "010", "08", "0x1F", "0X1f", "#ff", "-0x10", "+0x10", "0x", "#", "0", "00", "-", "+", "--5", "+-5", "-+5", "0x-5", "0x+5",
      "2147483647", "2147483648", "-2147483648", "-2147483649", "0x7fffffff", "0x80000000", "-0x80000000", "-0x80000001", "017777777777", "020000000000",
      "9223372036854775807", "9223372036854775808", "-9223372036854775808", "-9223372036854775809", "0x7fffffffffffffff", "0x8000000000000000", "-0x8000000000000000",
      "1L", "1l", "1.0", "1.5", "-1.5", "1e3", "1E3", "1.5f", "1.5F", "1.5d", "1.5D", "NaN", "Infinity", "-Infinity", "+Infinity", "inf", "nan", ".5", "5.", "0x1p3", "0x1.8p1", "1e400", "1e-400", "1e39", "3.4028236e38",
      " 1.5 ", "1,5", "abc", "1.5.5", "0.1", "0.10000000149011612", "16777217", "1e-46", "4.9e-324", "2.4e-324",
      "hello", "a\\nb", "a\\tb", "a\\rb", "a\\0b", "a\\\\b", "a\\\"b", "a\\$b", "a\\qb", "trailing\\", "\\", "\\u0041", "plain \"quoted\" $x", "é", "ctl\u0001x",
      "AAAA", "AA==", "AQID", "AQIDBA==", "AQIDBAU=", "A", "AAA", "A===", "!!!!", "AA=A", "aGVsbG8gd29ybGQ=", "aGVsbG8gd29ybGQ", "aGVs\nbG8=", " AAAA", "0x[0102]", "1_000" };
    for (int t=0; t<TYPE_IDS.length; ++t)
    {
      final int typeId = TYPE_IDS[t];
      for (int i=0; i<ins.length; ++i)
      {
        final String in = ins[i];
        out.println("D\t" + typeId + "\t" + esc(in) + "\t" + res(new Call() { public String run() {
          Value x = Value.defaultForType(typeId).decodeString(in);
          return x.typeId() + ":" + bin(x) + ":" + (x instanceof Str ? ((Str)x).val : "");
        } }));
      }
    }

    // decodeBinary
    String[] bins = { "", "00", "01", "02", "03", "ff", "0000", "0001", "0100", "ffff", "00000000", "0000000000000000", "ffffffffffffffff", "7fc00000", "7fc00001", "ffc00000", "80000000",
      "7ff8000000000000", "7ff8000000000001", "8000000000000000", "3ff0000000000000", "3f800000", "000100", "000161", "00026100", "00026161", "0003616200", "000361", "0005e9ff800100",
      "000301", "0003010203", "000301020304", "0000ff", "ffff00", "0002000000", "000200", "01020304050607", "0102030405060708090a" };
    for (int t=0; t<TYPE_IDS.length; ++t)
    {
      final int typeId = TYPE_IDS[t];
      for (int i=0; i<bins.length; ++i)
      {
        final String in = bins[i];
        out.println("B\t" + typeId + "\t" + in + "\t" + res(new Call() { public String run() throws Exception {
          Buf b = new Buf(unhex(in));
          Value x = Value.defaultForType(typeId).decodeBinary(b);
          return x.typeId() + ":" + bin(x) + ":" + b.pos + ":" + (x instanceof Str ? ((Str)x).val : "");
        } }));
      }
    }

    // defaultForType / make range checks
    for (int i=-1; i<=10; ++i)
    {
      final int id = i;
      out.println("T\t" + id + "\t" + res(new Call() { public String run() { Value x = Value.defaultForType(id); return x.typeId() + ":" + bin(x); } }));
    }
    out.println("T\t101\t" + res(new Call() { public String run() { Value x = Value.defaultForType(101); return x.typeId() + ":" + bin(x); } }));
    final int[] ranges = { -1, 0, 255, 256, 65535, 65536, Integer.MIN_VALUE, Integer.MAX_VALUE };
    for (int i=0; i<ranges.length; ++i)
    {
      final int x = ranges[i];
      out.println("R\t2\t" + x + "\t" + res(new Call() { public String run() { return bin(sedona.Byte.make(x)); } }));
      out.println("R\t3\t" + x + "\t" + res(new Call() { public String run() { return bin(sedona.Short.make(x)); } }));
    }
    out.close();
  }

//////////////////////////////////////////////////////////////////////////
// Depend / KitPart / KitFile
//////////////////////////////////////////////////////////////////////////

  static String describe(Depend d)
  {
    StringBuilder s = new StringBuilder();
    s.append(d.toString()).append('|').append(d.name()).append('|').append(d.size()).append('|').append(d.hashCode());
    for (int i=0; i<d.size(); ++i)
      s.append('|').append(d.version(i)).append(',').append(d.isPlus(i)).append(',').append(d.isExact(i)).append(',')
       .append(d.isRange(i)).append(',').append(d.endVersion(i)).append(',').append(d.checksum(i));
    return s.toString();
  }

  static void depend(File outDir) throws Exception
  {
    PrintWriter out = open(outDir, "core_depend.txt");
    String[] ins = { "foo 1.2", "foo 1.2.64", "foo 0+", "foo 1.2+", "foo 1.2.64=", "foo 1.2.64=,0xaabbccdd", "foo 1.2-1.4", "foo 1.2,1.4",
      "foo 0x1b02d4fc", "foo 1.0, 0x1b02d4fc", "foo 1", "foo 1.2.3.4", "foo 1.2.3.4.5.6.7.8", "foo 1.2.3.4.5.6.7.8.9", "foo   1.2  +  ", "foo 1.2 - 1.4", "foo 1.2 -1.4",
      "foo 1.2 , 1.4 , 2+", "foo 1.2,1.4=,2.0-3,0x12345678", "foo 0xaabbccdd,0x1b02d4fc", "foo 0xAABBCCDD", "foo 0x12", "foo 0x", "foo 0xffffffff", "foo 0x123456789",
      "foo 0x1b02d4fc, 1.0", "foo 0x1b02d4fc,1.0+", "foo 1.0+, 0x1b02d4fc, 2.0", "foo 1.2-4", "foo 1.2-1", "foo 2-1", "foo 1.", "foo 1..2", "foo .1", "foo 1.2.", "foo 01.002",
      "foo 4294967297", "foo 2147483648", "foo 99999999999999999999", "", " ", "foo", "foo ", " foo 1.0", "foo 1.0 x", "foo x", "foo 1.0+=", "foo 1.0=+", "foo 1.0,", "foo ,1.0",
      "foo 1.0-", "foo -1.0", "foo 1.0--2.0", "foo 1.0 2.0", "foo\t1.0", "foo 1.0\n", "féo 1.0", "foo::bar 1.0", "a 1", "sys 1.2", "sys 1.2+", "sys 1.2.29=", "sys 0xd3984c51",
      "sys 1.2.29, 0xd3984c51", "foo 0x1b02d4fc ", "foo 0x1b02d4fc,", "foo 0 x12", "foo 0X12", "foo 1.2+,1.0=", "foo 1.2=,1.2.0=", "foo 1.2-1.4,2.0-2.5", "foo 1.2.3-1.2.3",
      "foo 0", "foo 0=", "foo 0-0", "foo 0.0.0.0+" };
    String[] vers = { "0", "1", "1.0", "1.1", "1.2", "1.2.0", "1.2.1", "1.2.29", "1.2.63", "1.2.64", "1.2.64.1", "1.2.65", "1.3", "1.4", "1.4.0", "1.4.99", "1.5", "2", "2.0", "2.0.1", "2.5", "2.5.1",
      "3", "3.9", "4", "4.0.99", "4.2", "5", "0.9", "0.0.0.0", "1.0.0.0", "10.2", "1.20" };
    int[] sums = { -1, 0xaabbccdd, 0x1b02d4fc, 0x12345678, 0xd3984c51, 0, 0x12 };
    List<String> valid = new ArrayList<String>();
    for (int i=0; i<ins.length; ++i)
    {
      final String in = ins[i];
      String r = res(new Call() { public String run() { return describe(Depend.parse(in)); } });
      out.println("P\t" + esc(in) + "\t" + r);
      if (r.startsWith("=")) valid.add(in);
    }
    for (int i=0; i<valid.size(); ++i)
    {
      final Depend d = Depend.parse(valid.get(i));
      out.println("E\t" + esc(valid.get(i)) + "\t" + res(new Call() { public String run() { return ""+d.equals(Depend.parse(d.toString())); } }) + "\t" + d.equals(Depend.parse("foo 1.2")));
      StringBuilder s = new StringBuilder();
      for (int v=-1; v<vers.length; ++v)
        for (int c=0; c<sums.length; ++c)
        {
          Version ver = v < 0 ? null : new Version(vers[v]);
          s.append(d.match(ver, sums[c]) ? 'T' : 'F');
        }
      s.append(':');
      for (int v=0; v<vers.length; ++v) s.append(d.match(new Version(vers[v])) ? 'T' : 'F');
      s.append(':');
      for (int c=0; c<sums.length; ++c) s.append(d.match(sums[c]) ? 'T' : 'F');
      out.println("M\t" + esc(valid.get(i)) + "\t" + s);
    }
    StringBuilder vs = new StringBuilder("VERS");
    for (int v=0; v<vers.length; ++v) vs.append('\t').append(vers[v]);
    out.println(vs);
    StringBuilder cs = new StringBuilder("SUMS");
    for (int c=0; c<sums.length; ++c) cs.append('\t').append(sums[c]);
    out.println(cs);
    for (int c=0; c<sums.length; ++c)
    {
      Depend d = Depend.makeChecksum("kit", sums[c]);
      out.println("C\t" + sums[c] + "\t" + describe(d) + "\t" + d.match(sums[c]) + "\t" + d.match(new Version("1.0"), sums[c]) + "\t" + d.match(new Version("1.0")) + "\t" + d.match(0x77));
    }

    // XElem.getDepend
    String[] xs = { "<x on='foo 1.2'/>", "<x on='bad'/>", "<x/>", "<x on=''/>" };
    for (int i=0; i<xs.length; ++i)
    {
      final String x = xs[i];
      out.println("X\t" + esc(x) + "\t" + res(new Call() { public String run() throws Exception { return XParser.make("t.xml", new ByteArrayInputStream(x.getBytes("UTF-8"))).parse().getDepend("on").toString(); } })
        + "\t" + res(new Call() { public String run() throws Exception { return Depend.decodeXml(XParser.make("t.xml", new ByteArrayInputStream(x.getBytes("UTF-8"))).parse()).toString(); } }));
    }

    String[] parts = { "sys-d3984c51", "foo-0", "foo-ffffffff", "foo-FFFFFFFF", "foo-123456789", "foo-1b02d4fc", "foo", "-12", "foo-", "foo-xyz", "foo-bar-12", "foo--12", "foo-+12", "foo-7fffffffffffffff",
      "foo-8000000000000000", "", "a-b", "a-1 ", "é-1f" };
    for (int i=0; i<parts.length; ++i)
    {
      final String in = parts[i];
      out.println("K\t" + esc(in) + "\t" + res(new Call() { public String run() { KitPart p = KitPart.parse(in); return p.name + "|" + p.checksum + "|" + p.key + "|" + p + "|" + p.hashCode() + "|" + p.version; } }));
    }
    int[] ksums = { 0, 1, -1, 0x1b02d4fc, 0xd3984c51, Integer.MIN_VALUE, Integer.MAX_VALUE };
    for (int i=0; i<ksums.length; ++i)
    {
      KitPart p = new KitPart("kit", ksums[i], new Version("1.2.3"));
      out.println("N\t" + ksums[i] + "\t" + p.key + "\t" + p.hashCode() + "\t" + p.version + "\t" + p.equals(new KitPart("kit", ksums[i])) + "\t" + p.equals(new KitPart("kit2", ksums[i])));
    }

    String[] files = { "sys-d3984c51-1.2.29.kit", "foo-0-1.kit", "foo-ffffffff-1.0.kit", "foo-1-2", "foo.kit", "foo-1.kit", "foo-1-2-3.kit", "foo-xyz-1.0.kit", "foo-12-abc.kit",
      "foo-12-.kit", "-12-1.0.kit", "foo--1.0.kit", "dir/foo-12-1.0.kit", "foo-12-1.0.KIT", "foo-123456789-1.0.kit", ".kit", "foo-12-1.0.0.0.5.kit" };
    for (int i=0; i<files.length; ++i)
    {
      final String in = files[i];
      out.println("F\t" + esc(in) + "\t" + res(new Call() { public String run() { KitFile k = new KitFile(new File(in)); return k.name + "|" + k.checksum + "|" + k.version + "|" + k + "|" + k.hashCode() + "|" + KitFile.isKitFile(new File(in)); } }));
    }
    out.close();
  }

//////////////////////////////////////////////////////////////////////////
// Facets
//////////////////////////////////////////////////////////////////////////

  static String facetsXml(Facets f) throws Exception
  {
    ByteArrayOutputStream bout = new ByteArrayOutputStream();
    XWriter w = new XWriter(bout);
    f.encodeXml(w, 2);
    w.close();
    return new String(bout.toByteArray(), "UTF-8");
  }

  static String keys(Facets f)
  {
    String[] k = f.keys();
    StringBuilder s = new StringBuilder();
    for (int i=0; i<k.length; ++i) { if (i > 0) s.append(','); s.append(k[i]); }
    return s.toString();
  }

  static void facets(File outDir) throws Exception
  {
    PrintWriter out = open(outDir, "core_facets.txt");
    Random r = new Random(77);
    List<String> pool = new ArrayList<String>(Arrays.asList(new String[] { "min", "max", "unit", "readonly", "config", "asStr", "niagaraIcon", "precision", "trueText", "falseText",
      "range", "defaultOnClone", "fieldWidth", "summary", "operator", "hidden", "nullable", "ordinal", "multiLine", "a", "b", "c", "d", "e", "f", "g", "h", "i", "Aa", "BB", "AaAa", "BBBB", "AaBB", "BBAa", "x1", "x2", "x3" }));
    for (int i=0; i<60; ++i) pool.add("k" + i);
    // Keys that pile up in one bucket: eight whose hashes agree in the low 6 bits and seven
    // more that agree with them in the low 5 bits only.  While the table has 32 buckets or
    // fewer they all share a bucket, and the ninth key there makes HashMap grow the table
    // (instead of treeifying the bucket); with 64 buckets they split 8 / 7.  A ninth key
    // agreeing in the low 6 bits would make HashMap turn the bucket into a tree, whose
    // iteration order the port does not reproduce.
    List<String> colliders = new ArrayList<String>();
    for (int i=0; colliders.size() < 8; ++i) { String k = "c" + i; int h = k.hashCode(); h ^= (h >>> 16); if ((h & 63) == 5) colliders.add(k); }
    for (int i=0; colliders.size() < 15; ++i) { String k = "f" + i; int h = k.hashCode(); h ^= (h >>> 16); if ((h & 63) == 37) colliders.add(k); }
    for (int c=0; c<400; ++c)
    {
      final Facets f = new Facets();
      StringBuilder ops = new StringBuilder();
      int n = c < 20 ? c : (c < 300 ? r.nextInt(14) : r.nextInt(70));
      int span = c % 7 == 0 ? pool.size() : (c % 7 == 1 ? 10 : 30 + r.nextInt(pool.size()-30));
      for (int i=0; i<n; ++i)
      {
        String name = c >= 380 ? colliders.get(r.nextInt(colliders.size())) : pool.get(r.nextInt(span));
        if (c < 380 && r.nextInt(6) == 0) { f.remove(name); ops.append("\tr:").append(name); continue; }
        Value v;
        switch (r.nextInt(7))
        {
          case 0: v = Bool.make(r.nextBoolean()); break;
          case 1: v = Int.make(r.nextInt(2000)-1000); break;
          case 2: v = sedona.Float.make(r.nextInt(1000)/10f); break;
          case 3: v = Str.make("s" + r.nextInt(100) + (r.nextBoolean() ? " <&\">'" : "")); break;
          case 4: v = sedona.Long.make(r.nextLong()); break;
          case 5: v = sedona.Double.make(r.nextInt(1000)/7d); break;
          default: v = Bool.TRUE; break;
        }
        f.set(name, v);
        ops.append("\ts:").append(Type.predefinedName(v.typeId())).append(':').append(name).append(':').append(esc(v.encodeString()));
      }
      out.println("F\t" + n + ops);
      out.println("=\t" + f.size() + "\t" + f.isEmpty() + "\t" + keys(f) + "\t" + esc(f.toString()) + "\t" + esc(facetsXml(f)));
    }

    // typed getters, read-only
    final Facets f = new Facets();
    f.sets("s", "str").setb("b", true).seti("i", 42).setf("f", 1.5f).set("l", sedona.Long.make(7)).set("n", Bool.NULL).set("ctl", Str.make("a\u0001b"));
    String[] names = { "s", "b", "i", "f", "l", "n", "zz" };
    for (int i=0; i<names.length; ++i)
    {
      final String n = names[i];
      out.println("G\t" + n
        + "\t" + res(new Call() { public String run() { return f.gets(n); } })
        + "\t" + res(new Call() { public String run() { return f.gets(n, "def"); } })
        + "\t" + res(new Call() { public String run() { return ""+f.getb(n); } })
        + "\t" + res(new Call() { public String run() { return ""+f.getb(n, true); } })
        + "\t" + res(new Call() { public String run() { return ""+f.geti(n); } })
        + "\t" + res(new Call() { public String run() { return ""+f.geti(n, -1); } })
        + "\t" + res(new Call() { public String run() { return ""+f.getf(n); } })
        + "\t" + res(new Call() { public String run() { return ""+f.getf(n, 9.5f); } })
        + "\t" + res(new Call() { public String run() { return ""+f.get(n); } }));
    }
    out.println("S\t" + res(new Call() { public String run() { return f.toString(); } }) + "\t" + res(new Call() { public String run() throws Exception { return facetsXml(f); } }));
    out.println("O\t" + f.isRO() + "\t" + f.ro().isRO() + "\t" + res(new Call() { public String run() { f.seti("i", 1); return "ok"; } })
      + "\t" + res(new Call() { public String run() { f.remove("i"); return "ok"; } })
      + "\t" + res(new Call() { public String run() { Facets.empty.setb("x", true); return "ok"; } })
      + "\t" + Facets.empty.isRO() + "\t" + Facets.empty.size() + "\t" + esc(Facets.empty.toString()) + "\t" + esc(facetsXml(Facets.empty)));

    // decodeXml
    String[] xs = { "<facets/>", "<facets><int name='a' val='5'/><str name='b' val='x\\ny'/><bool name='c' val='true'/><float name='d' val='1.50'/><long name='e' val='-9'/><double name='g' val='1e3'/><byte name='h' val='0xff'/><short name='i' val='010'/><sys::Buf name='j' val='AQID'/></facets>",
      "<facets><foo name='a' val='1'/></facets>", "<facets><int val='1'/></facets>", "<facets><int name='a'/></facets>", "<facets><int name='a' val='x'/></facets>",
      "<facets><void name='a' val='x'/></facets>", "<facets><bool name='a' val='yes'/></facets>", "<facets><int name='a' val='1'/><int name='a' val='2'/></facets>",
      "<facets><byte name='a' val='256'/></facets>", "<facets>text<int name='a' val='1'/>more</facets>", "<other><int name='a' val='1'/></other>",
      "<facets><str name='a' val='bad\\q'/></facets>", "<facets><float name='a' val='null'/><bool name='b' val='null'/><double name='c' val='NaN'/></facets>" };
    for (int i=0; i<xs.length; ++i)
    {
      final String x = xs[i];
      out.println("X\t" + esc(x) + "\t" + res(new Call() { public String run() throws Exception {
        Facets d = Facets.decodeXml(XParser.make("t.xml", new ByteArrayInputStream(x.getBytes("UTF-8"))).parse());
        return d.isRO() + "|" + keys(d) + "|" + d + "|" + facetsXml(d);
      } }));
    }
    out.println("X\t" + NULL + "\t" + res(new Call() { public String run() throws Exception { Facets d = Facets.decodeXml(null); return d.isRO() + "|" + keys(d) + "|" + d + "|" + facetsXml(d); } }));
    out.close();
  }

//////////////////////////////////////////////////////////////////////////
// Manifests
//////////////////////////////////////////////////////////////////////////

  static String facetLines(Facets f, String indent)
  {
    StringBuilder s = new StringBuilder();
    String[] keys = f.keys();
    for (int i=0; i<keys.length; ++i)
    {
      final Value v = f.get(keys[i]);
      s.append(indent).append("FACET\t").append(Type.predefinedName(v.typeId())).append('\t').append(esc(keys[i])).append('\t')
       .append(res(new Call() { public String run() { return v.encodeString(); } })).append('\n');
    }
    return s.toString();
  }

  static String listing(final KitManifest km)
  {
    StringBuilder s = new StringBuilder();
    s.append("KIT\t").append(km.name).append('\t').append(Integer.toHexString(km.checksum)).append('\t')
     .append(Integer.toHexString(new KitChecksum().compute(km))).append('\t').append(km.version).append('\t')
     .append(esc(km.vendor)).append('\t').append(esc(km.description)).append('\t').append(km.hasNatives).append('\t').append(km.doc).append('\t')
     .append(esc(km.buildHost)).append('\t').append(km.buildTime == null ? NULL : km.buildTime.encode()).append('\t').append(km.part()).append('\n');
    for (int i=0; i<km.depends.length; ++i) s.append("DEP\t").append(km.depends[i]).append('\n');
    for (int i=0; i<km.types.length; ++i)
    {
      TypeManifest t = km.types[i];
      s.append("TYPE\t").append(t.id).append('\t').append(t.name).append('\t').append(t.qname).append('\t').append(esc(t.base)).append('\t')
       .append(t.sizeof).append('\t').append(t.flags).append('\t').append(TypeManifest.flagsToString(t.flags)).append('\t').append(t.isPrimitive()).append('\t')
       .append(t.facets.isRO()).append('\t').append(esc(t.facets.toString())).append('\n');
      s.append(facetLines(t.facets, ""));
      for (int j=0; j<t.slots.length; ++j)
      {
        final SlotManifest m = t.slots[j];
        s.append("SLOT\t").append(m.declaredId).append('\t').append(m.name).append('\t').append(m.qname).append('\t').append(m.type).append('\t')
         .append(m.flags).append('\t').append(SlotManifest.flagsToString(m.flags)).append('\t')
         .append(m.def == null ? NULL : m.def.typeId() + ":" + res(new Call() { public String run() { return m.def.encodeString(); } })).append('\t')
         .append(esc(m.facets.toString())).append('\n');
        s.append(facetLines(m.facets, ""));
      }
    }
    return s.toString();
  }

  static byte[] encode(KitManifest km) throws Exception
  {
    ByteArrayOutputStream bout = new ByteArrayOutputStream();
    XWriter w = new XWriter(bout);
    km.encodeXml(w);
    w.close();
    return bout.toByteArray();
  }

  static byte[] readAll(File f) throws Exception { return Files.readAllBytes(f.toPath()); }

  static byte[] readAll(InputStream in) throws Exception
  {
    ByteArrayOutputStream bout = new ByteArrayOutputStream();
    byte[] buf = new byte[4096];
    int n;
    while ((n = in.read(buf)) > 0) bout.write(buf, 0, n);
    return bout.toByteArray();
  }

  static List<File> goldenKits(File root)
  {
    File[] kits = new File(root, "testdata/golden/kits").listFiles();
    List<File> a = new ArrayList<File>();
    for (int i=0; i<kits.length; ++i) if (kits[i].getName().endsWith(".kit")) a.add(kits[i]);
    Collections.sort(a);
    return a;
  }

  static List<File> goldenManifests(File root)
  {
    List<File> a = new ArrayList<File>();
    File[] dirs = new File(root, "testdata/golden/manifests").listFiles();
    for (int i=0; i<dirs.length; ++i)
    {
      if (!dirs[i].isDirectory()) continue;
      File[] fs = dirs[i].listFiles();
      for (int j=0; j<fs.length; ++j) if (fs[j].getName().endsWith(".xml")) a.add(fs[j]);
    }
    Collections.sort(a);
    return a;
  }

  static void manifestEntry(PrintWriter out, File outDir, String rel, byte[] xml, String locName) throws Exception
  {
    KitManifest km = KitManifest.fromXml(XParser.make(locName, new ByteArrayInputStream(xml)).parse());
    byte[] re = encode(km);
    boolean same = Arrays.equals(re, xml);
    out.println("FILE\t" + rel + "\t" + crc(xml) + "\t" + crc(re) + "\t" + re.length + "\t" + (same ? "SAME" : "DIFF"));
    out.print(listing(km));
    // the re-encoding, stored once per manifest (a kit's manifest.xml and the manifest
    // database file of the same kit are the same document)
    File d = new File(outDir, "core_reencoded");
    d.mkdirs();
    File f = new File(d, km.part() + ".xml");
    if (f.exists()) { if (!Arrays.equals(readAll(f), re)) throw new Exception("re-encodings differ: " + rel); }
    else Files.write(f.toPath(), re);
    // re-decode of the re-encoding must be stable
    KitManifest km2 = KitManifest.fromXml(XParser.make(locName, new ByteArrayInputStream(re)).parse());
    out.println("AGAIN\t" + Arrays.equals(encode(km2), re));
  }

  static void manifests(File root, File outDir) throws Exception
  {
    PrintWriter out = open(outDir, "core_manifests.txt");
    List<File> kits = goldenKits(root);
    for (int i=0; i<kits.size(); ++i)
    {
      ZipFile zip = new ZipFile(kits.get(i));
      byte[] xml = readAll(zip.getInputStream(zip.getEntry("manifest.xml")));
      zip.close();
      manifestEntry(out, outDir, "kits/" + kits.get(i).getName(), xml, kits.get(i).getName());
    }
    List<File> mfs = goldenManifests(root);
    for (int i=0; i<mfs.size(); ++i)
      manifestEntry(out, outDir, "manifests/" + mfs.get(i).getParentFile().getName() + "/" + mfs.get(i).getName(), readAll(mfs.get(i)), mfs.get(i).getName());

    // hand-made manifests: every optional thing absent / odd values / errors
    String[] xs = {
      "<kitManifest name='k' checksum='0'/>",
      "<kitManifest name='k' checksum='ffffffff' hasNatives='true' doc='true' version='1.0' vendor='V &amp; W' description='d &lt;x&gt;' buildHost='h' buildTime='2020-02-29T23:59:59.999Z'><depends><depend on='sys 1.2 , 0x12'/><other/></depends>"
        + "<type id='0' name='A' sizeof='4' flags='ai' base='sys::Component'><facets><str name='z' val='q'/><bool name='y' val='true'/><int name='x' val='3'/></facets>"
        + "<slot id='0' name='p' type='int' flags='c' default='0x10'/><slot id='1' name='q' type='sys::Buf' flags='cs' default='hi there'><facets><int name='max' val='8'/></facets></slot>"
        + "<slot id='2' name='r' type='sys::Buf' default='AQID'/><slot id='3' name='act' type='void' flags='a'/><slot id='4' name='act2' type='int' flags='ao' default='5'/>"
        + "<slot id='5' name='f' type='float' default='null'/><slot id='6' name='g' type='double'/><slot id='7' name='b' type='bool' default='null'/><slot id='8' name='l' type='long' flags='zq' default='-0x10'/>"
        + "<slot id='9' name='s' type='sys::Buf' flags='s'/><slot id='10' name='by' type='byte' default='255'/><slot id='11' name='sh' type='short' default='65535'/></type>"
        + "<type id='1' name='B'/></kitManifest>",
      "<kitManifest name='k' checksum='xyz'/>", "<kitManifest name='k'/>", "<kitManifest checksum='1'/>", "<other name='k' checksum='1'/>",
      "<kitManifest name='k' checksum='1'><type id='1' name='A'/></kitManifest>",
      "<kitManifest name='k' checksum='1'><type id='0' name='A'><slot id='1' name='a' type='int'/></type></kitManifest>",
      "<kitManifest name='k' checksum='1'><type id='0' name='A'><slot id='0' name='a' type='sys::Component'/></type></kitManifest>",
      "<kitManifest name='k' checksum='1'><type id='0' name='A'><slot id='0' name='a' type='sys::Component' flags='a'/></type></kitManifest>",
      "<kitManifest name='k' checksum='1'><type id='0' name='A'><slot id='0' name='a' type='int' default='x'/></type></kitManifest>",
      "<kitManifest name='k' checksum='1'><type id='0' name='A'><slot id='0' type='int'/></type></kitManifest>",
      "<kitManifest name='k' checksum='1'><type id='x' name='A'/></kitManifest>",
      "<kitManifest name='k' checksum='1'><type id='0'/></kitManifest>",
      "<kitManifest name='k' checksum='1' version='1.x'/>", "<kitManifest name='k' checksum='1' hasNatives='yes'/>", "<kitManifest name='k' checksum='1' buildTime='yesterday'/>",
      "<kitManifest name='k' checksum='1'><depends><depend on='bad'/></depends></kitManifest>", "<kitManifest name='k' checksum='1'><depends><depend/></depends></kitManifest>",
      "<kitManifest name='k' checksum='-1'/>", "<kitManifest name='k' checksum='1ffffffff'/>",
      "<kitManifest name='k' checksum='1'><type id='0' name='A' sizeof='x'/></kitManifest>",
      "<kitManifest name='k' checksum='1'><type id='0' name='A'><slot id='0' name='a' type='sys::Buf' flags='s' default='ctl&#1;x'/></type></kitManifest>",
    };
    PrintStream saved0 = System.out;
    System.setOut(new PrintStream(new ByteArrayOutputStream()));
    for (int i=0; i<xs.length; ++i)
    {
      final String x = xs[i];
      out.println("X\t" + esc(x) + "\t" + res(new Call() { public String run() throws Exception {
        KitManifest km = KitManifest.fromXml(XParser.make("t.xml", new ByteArrayInputStream(x.getBytes("UTF-8"))).parse());
        return listing(km);
      } }) + "\t" + res(new Call() { public String run() throws Exception {
        KitManifest km = KitManifest.fromXml(XParser.make("t.xml", new ByteArrayInputStream(x.getBytes("UTF-8"))).parse());
        return new String(encode(km), "UTF-8");
      } }) + "\t" + res(new Call() { public String run() throws Exception {
        KitManifest km = new KitManifest("other");
        km.decodeXml(XParser.make("t.xml", new ByteArrayInputStream(x.getBytes("UTF-8"))).parse());
        return "ok";
      } }));
    }

    System.setOut(saved0);

    // a manifest built in memory, the way the compiler does
    KitManifest km = new KitManifest("made");
    km.version = new Version("3.1.4");
    km.vendor = "Acme";
    km.depends = new Depend[] { Depend.parse("sys 1.2"), Depend.makeChecksum("inet", 0x25648ba7) };
    Facets tf = new Facets().sets("niagaraIcon", "module://x.png").setb("testonly", true).seti("ord", -3);
    TypeManifest t0 = new TypeManifest(km, 0, "Thing", tf, "sys::Component", 40, Type.PUBLIC);
    Facets sf = new Facets().seti("max", 16).sets("unit", "celsius").setf("min", -40f).setb("readonly", true).setb("summary", false);
    t0.slots = new SlotManifest[] {
      new SlotManifest(t0, 0, "temp", sf, "float", Slot.CONFIG, sedona.Float.make(21.5f)),
      new SlotManifest(t0, 1, "label", new Facets().seti("max", 8), "sys::Buf", Slot.CONFIG|Slot.AS_STR, Str.make("a \"b\"\n")),
      new SlotManifest(t0, 2, "raw", null, "sys::Buf", 0, new Buf(new byte[] { 1, 2, (byte)0xff })),
      new SlotManifest(t0, 3, "go", null, "void", Slot.ACTION|Slot.OPERATOR, null),
      new SlotManifest(t0, 4, "nan", null, "double", 0, sedona.Double.NULL),
      new SlotManifest(t0, 5, "nb", null, "bool", 0, Bool.NULL),
    };
    TypeManifest t1 = new TypeManifest(km, 1, "Hidden", null, null, 0, Type.ABSTRACT|Type.INTERNAL);
    t1.slots = new SlotManifest[0];
    km.types = new TypeManifest[] { t0, t1 };
    km.checksum = new KitChecksum().compute(km);
    out.println("MADE\t" + esc(listing(km)) + "\t" + esc(new String(encode(km), "UTF-8")));
    km.depends = null; km.buildHost = "host"; km.hasNatives = true;
    out.println("MADE2\t" + esc(new String(encode(km), "UTF-8")));

    // flags
    for (int i=0; i<32; ++i) out.println("SF\t" + i + "\t" + SlotManifest.flagsToString(i) + "\t" + TypeManifest.flagsToString(i));
    String[] fl = { "", "a", "c", "s", "o", "acso", "osca", "aa", "i", "ai", "ia", "x" };
    PrintStream saved = System.out;
    System.setOut(new PrintStream(new ByteArrayOutputStream()));
    for (int i=0; i<fl.length; ++i) out.println("FS\t" + fl[i] + "\t" + SlotManifest.stringToFlags(fl[i]) + "\t" + TypeManifest.stringToFlags(fl[i]));
    System.setOut(saved);
    out.close();
  }

//////////////////////////////////////////////////////////////////////////
// ManifestZipUtil
//////////////////////////////////////////////////////////////////////////

  static String zres(KitManifest[] ms)
  {
    StringBuilder s = new StringBuilder();
    for (int i=0; i<ms.length; ++i) { if (i > 0) s.append(','); s.append(ms[i] == null ? NULL : ms[i].part().toString() + "/" + ms[i].types.length); }
    return s.toString();
  }

  static void zipUtil(File root, File outDir) throws Exception
  {
    PrintWriter out = open(outDir, "core_zip.txt");
    String[] names = { "sys/sys-d3984c51.xml", "sox/sox-397a84dd.xml", "inet/inet-25648ba7.xml" };
    ByteArrayOutputStream bout = new ByteArrayOutputStream();
    ZipOutputStream zout = new ZipOutputStream(bout);
    for (int i=0; i<names.length; ++i)
    {
      zout.putNextEntry(new ZipEntry(i == 2 ? "inet-25648ba7.xml" : "manifests/" + names[i]));
      zout.write(readAll(new File(root, "testdata/golden/manifests/" + names[i])));
      zout.closeEntry();
    }
    zout.putNextEntry(new ZipEntry("manifests/bad/bad-11111111.xml"));
    zout.write("<notAManifest/>".getBytes("UTF-8"));
    zout.closeEntry();
    zout.putNextEntry(new ZipEntry("manifests/web/web-671fe803.xml"));
    zout.write(readAll(new File(root, "testdata/golden/manifests/web/web-671fe803.xml")));
    zout.closeEntry();
    zout.close();
    final byte[] zip = bout.toByteArray();
    Files.write(new File(outDir, "core_manifests.zip").toPath(), zip);

    String[][] cases = { { "sys-d3984c51" }, { "sox-397a84dd" }, { "inet-25648ba7", "sys-d3984c51" }, { "sys-d3984c51", "nope-12345678", "sox-397a84dd" }, { "nope-12345678" },
      { "sys-d3984c51", "sys-d3984c51" }, { "web-671fe803" }, { "bad-11111111", "web-671fe803" }, { "sys-d3984c51", "bad-11111111", "web-671fe803" }, { "bad-11111111" }, {} };
    PrintStream saved = System.out;
    System.setOut(new PrintStream(new ByteArrayOutputStream()));
    for (int i=0; i<cases.length; ++i)
    {
      final KitPart[] parts = new KitPart[cases[i].length];
      StringBuilder s = new StringBuilder();
      for (int j=0; j<parts.length; ++j) { parts[j] = KitPart.parse(cases[i][j]); s.append(j > 0 ? "," : "").append(cases[i][j]); }
      out.println("Z\t" + s + "\t" + res(new Call() { public String run() { return zres(ManifestZipUtil.extract(new Buf(zip.clone()), parts)); } }));
    }
    // plain XML instead of a zip
    final byte[] plain = readAll(new File(root, "testdata/golden/manifests/sys/sys-d3984c51.xml"));
    out.println("P\tsys-d3984c51\t" + res(new Call() { public String run() { return zres(new KitManifest[] { ManifestZipUtil.extract(new Buf(plain.clone()), KitPart.parse("sys-d3984c51")) }); } }));
    out.println("P\tother-12345678\t" + res(new Call() { public String run() { return zres(new KitManifest[] { ManifestZipUtil.extract(new Buf(plain.clone()), KitPart.parse("other-12345678")) }); } }));
    out.println("P\tsys-d3984c51,sox-397a84dd\t" + res(new Call() { public String run() { return zres(ManifestZipUtil.extract(new Buf(plain.clone()), new KitPart[] { KitPart.parse("sys-d3984c51"), KitPart.parse("sox-397a84dd") })); } }));
    out.println("G\tsys-d3984c51\t" + res(new Call() { public String run() { return zres(new KitManifest[] { ManifestZipUtil.extract(new Buf("garbage".getBytes()), KitPart.parse("sys-d3984c51")) }); } }));
    System.setOut(saved);
    out.close();
  }

//////////////////////////////////////////////////////////////////////////
// Fixture home
//////////////////////////////////////////////////////////////////////////

  static final String[][] FAKE_KITS = {
    // dir, file, mtime seconds (0 = directory)
    { "foo", "foo-11111111-1.0.kit", "1000" }, { "foo", "foo-22222222-1.0.5.kit", "5000" }, { "foo", "foo-33333333-1.2.kit", "2000" },
    { "foo", "foo-44444444-2.0.1.kit", "1500" }, { "foo", "foo-55555555-1.2.kit", "3000" }, { "foo", "readme.txt", "1" }, { "foo", "sub.kit", "0" },
    { "bar", "bar-aaaaaaaa-1.0.kit", "9000" }, { "bar", "bar-bbbbbbbb-1.0.kit", "8000" },
    { "baz", "baz-00000001-3.kit", "7000" }, { "baz", "baz-00000002-3.kit", "7000" }, { "baz", "baz-00000003-2.9.9.kit", "9999" },
    { "bad", "bad-xyz.kit", "1" }, { "bad", "bad-12-1.0.kit", "1" },
    { "empty", null, "0" },
  };

  static void fixture(File root, File home) throws Exception
  {
    if (home.exists() && home.list().length > 0) throw new Exception("fixture home must be empty: " + home);
    new File(home, "lib").mkdirs();
    Files.copy(new File(root, "lib/sedona.properties").toPath(), new File(home, "lib/sedona.properties").toPath());
    List<File> kits = goldenKits(root);
    for (int i=0; i<kits.size(); ++i)
    {
      String n = kits.get(i).getName();
      File d = new File(home, "kits/" + n.substring(0, n.indexOf('-')));
      d.mkdirs();
      Files.copy(kits.get(i).toPath(), new File(d, n).toPath());
    }
    for (int i=0; i<FAKE_KITS.length; ++i)
    {
      File d = new File(home, "kits/" + FAKE_KITS[i][0]);
      d.mkdirs();
      if (FAKE_KITS[i][1] == null) continue;
      File f = new File(d, FAKE_KITS[i][1]);
      if (FAKE_KITS[i][2].equals("0")) { f.mkdirs(); continue; }
      Files.write(f.toPath(), new byte[0]);
      f.setLastModified(java.lang.Long.parseLong(FAKE_KITS[i][2]) * 1000L);
    }
    // platforms: the repo's db plus an svm directory
    File par = new File(home, "platforms/db/tridium/generic/unix/1.2.29/.par");
    par.mkdirs();
    Files.copy(new File(root, "platforms/db/tridium/generic/unix/1.2.29/.par/platformManifest.xml").toPath(), new File(par, "platformManifest.xml").toPath());
    new File(par, "svm").mkdirs();
    Files.write(new File(par, "svm/app.sax").toPath(), "<sedonaApp/>".getBytes());
    Files.write(new File(par, "svm/kits.scode").toPath(), new byte[] { 1, 2, 3 });
    Files.write(new File(par, "svm/svm").toPath(), "#!/bin/sh\n".getBytes());
  }

//////////////////////////////////////////////////////////////////////////
// KitDb
//////////////////////////////////////////////////////////////////////////

  static String names(KitFile[] k)
  {
    StringBuilder s = new StringBuilder();
    for (int i=0; i<k.length; ++i) { if (i > 0) s.append(','); s.append(k[i]); }
    return s.toString();
  }

  static String rel(File home, File f) throws Exception
  {
    String h = home.getCanonicalPath();
    String p = f.getPath();
    return p.startsWith(h) ? p.substring(h.length()).replace(File.separatorChar, '/') : p;
  }

  static void kitDb(final File home, File outDir) throws Exception
  {
    PrintWriter out = open(outDir, "core_kitdb.txt");
    String[] kits = KitDb.kits();
    Arrays.sort(kits);
    out.println("KITS\t" + TextUtil.join(kits, ","));
    String[] ns = { "foo", "bar", "baz", "bad", "empty", "missing", "sys" };
    for (int i=0; i<ns.length; ++i)
    {
      final String n = ns[i];
      out.println("L\t" + n + "\t" + res(new Call() { public String run() { return names(KitDb.list(n)); } })
        + "\t" + res(new Call() { public String run() { return ""+KitDb.matchBest(n); } }));
    }
    String[] ds = { "foo 1.0", "foo 1.0=", "foo 1.0+", "foo 1.2", "foo 1.2+", "foo 1.0-1.2", "foo 2", "foo 3", "foo 0x33333333", "foo 1.2,0x33333333", "foo 1.2,0x55555555", "foo 1.0,0x55555555",
      "foo 0x99999999", "foo 0+", "bar 1.0", "bar 0xbbbbbbbb", "bar 0+", "baz 3", "baz 0+", "baz 2+", "baz 2.9", "baz 0x00000001", "empty 0+", "missing 0+", "sys 1.2", "sys 1.3", "sys 0xd3984c51", "sys 0xd3984c52" };
    for (int i=0; i<ds.length; ++i)
    {
      final Depend d = Depend.parse(ds[i]);
      out.println("D\t" + ds[i] + "\t" + res(new Call() { public String run() { return names(KitDb.matchAll(d)); } })
        + "\t" + res(new Call() { public String run() { return ""+KitDb.matchBest(d); } }));
    }
    out.println("F\t" + rel(home, KitDb.toDir("foo")) + "\t" + rel(home, KitDb.toFile("foo", 0x1b02d4fc, new Version("1.2.3"))) + "\t" + rel(home, KitDb.toFile("foo", -1, new Version("1"))) + "\t" + rel(home, KitDb.dir));
    out.close();
  }

//////////////////////////////////////////////////////////////////////////
// Schema
//////////////////////////////////////////////////////////////////////////

  static class TestComp extends Component
  {
    TestComp(Type t) { super(t); }
    public int id() { return 7; }
    public String name() { return "comp"; }
    public Component getParent() { return null; }
    public Component[] getChildren() { return new Component[0]; }
    public Component getChild(String name) { return null; }
    public Link[] links() { return Link.none; }
  }

  static String slotNames(Slot[] s)
  {
    StringBuilder b = new StringBuilder();
    for (int i=0; i<s.length; ++i) { if (i > 0) b.append(','); b.append(s[i].name); }
    return b.toString();
  }

  static String valStr(final Value v)
  {
    if (v == null) return NULL;
    return v.typeId() + ":" + res(new Call() { public String run() { return v.encodeString(); } });
  }

  static void dumpSchema(PrintWriter out, Schema schema) throws Exception
  {
    out.println("KEY\t" + schema.key + "\t" + schema + "\t" + schema.kits.length);
    for (int k=0; k<schema.kits.length; ++k)
    {
      Kit kit = schema.kits[k];
      out.println("KIT\t" + kit.id + "\t" + kit.name + "\t" + kit + "\t" + Integer.toHexString(kit.checksum) + "\t" + kit.types.length + "\t" + kit.manifest.part()
        + "\t" + (schema.kit(kit.id) == kit) + "\t" + (schema.kit(kit.name) == kit) + "\t" + (kit.schema == schema));
      for (int t=0; t<kit.types.length; ++t)
      {
        Type type = kit.types[t];
        out.println("TYPE\t" + type.id + "\t" + type.name + "\t" + type.qname + "\t" + (type.base == null ? NULL : type.base.qname) + "\t" + type.manifest.flags
          + "\t" + type.isaComponent() + "\t" + type.isAbstract() + "\t" + type.isPublic() + "\t" + type.isPrimitive() + "\t" + type.isInteger()
          + "\t" + type.slots.length + "\t" + esc(type.facets.toString()) + "\t" + valStr(type.facet("niagaraIcon")) + "\t" + valStr(type.facet("niagaraIcon", true))
          + "\t" + (kit.type(type.id) == type) + "\t" + (kit.type(type.name) == type) + "\t" + (schema.type(type.qname) == type) + "\t" + type.manifest.qname + "\t" + type.hashCode());
        for (int s=0; s<type.slots.length; ++s)
        {
          Slot slot = type.slots[s];
          out.println("SLOT\t" + slot.id + "\t" + slot.name + "\t" + slot.qname + "\t" + slot + "\t" + slot.parent.qname + "\t" + slot.type.qname + "\t" + slot.flags
            + "\t" + valStr(slot.def()) + "\t" + slot.isProp() + "\t" + slot.isAction() + "\t" + slot.isConfig() + "\t" + slot.isRuntime() + "\t" + slot.isAsStr() + "\t" + slot.isOperator()
            + "\t" + esc(slot.facets.toString()) + "\t" + slot.manifest.declaredId + "\t" + slot.manifest.qname
            + "\t" + (type.slot(slot.id) == slot) + "\t" + (type.slot(slot.name) == slot) + "\t" + (type.slot(slot.name, true) == slot));
        }
        out.println("PROPS\t" + slotNames(type.props()) + "\t" + slotNames(type.configProps()) + "\t" + slotNames(type.runtimeProps()));
      }
    }
  }

  static KitPart[] x86Parts(File root) throws Exception
  {
    XElem xml = XParser.make(new File(root, "scode/x86-test.xml")).parse();
    XElem[] deps = xml.elems("depend");
    KitPart[] parts = new KitPart[deps.length];
    for (int i=0; i<deps.length; ++i) parts[i] = KitPart.forLocalKit(deps[i].getDepend("on").name());
    return parts;
  }

  static void schema(final File root, final File home, File outDir) throws Exception
  {
    PrintWriter out = open(outDir, "core_schema.txt");

    // resolve the kit list of scode/x86-test.xml against the kit database
    XElem xml = XParser.make(new File(root, "scode/x86-test.xml")).parse();
    XElem[] deps = xml.elems("depend");
    final KitPart[] parts = new KitPart[deps.length];
    for (int i=0; i<deps.length; ++i)
    {
      Depend d = deps[i].getDepend("on");
      KitFile best = KitDb.matchBest(d);
      parts[i] = KitPart.forLocalKit(d.name());
      out.println("DEP\t" + d + "\t" + best + "\t" + parts[i] + "\t" + best.version + "\t" + Integer.toHexString(best.checksum));
    }
    out.println("NOLOCAL\t" + res(new Call() { public String run() throws Exception { return ""+KitPart.forLocalKit("nosuchkit"); } })
      + "\t" + res(new Call() { public String run() throws Exception { return ""+ManifestDb.loadForLocalKit("empty"); } })
      + "\t" + res(new Call() { public String run() throws Exception { return ""+ManifestDb.loadForLocalKit("foo"); } }));

    final Schema schema = Schema.load(parts);
    dumpSchema(out, schema);
    out.println("CACHED\t" + (Schema.load(x86Parts(root)) == schema) + "\t" + schema.equivalent(Schema.load(x86Parts(root))));

    // manifests written back to the manifest database
    String[] installed = ManifestDb.listInstalledKits();
    Arrays.sort(installed);
    for (int i=0; i<installed.length; ++i)
    {
      KitPart[] ps = ManifestDb.listInstalledParts(installed[i]);
      for (int j=0; j<ps.length; ++j)
      {
        File f = ManifestDb.toFile(ps[j]);
        out.println("MF\t" + installed[i] + "\t" + ps[j] + "\t" + rel(home, f) + "\t" + crc(readAll(f)) + "\t" + f.length());
      }
    }
    out.println("NOPARTS\t" + ManifestDb.listInstalledParts("nosuchkit").length);

    // lookups
    String[] qs = { "int", "bool", "void", "str", "sys::Component", "sys::Nope", "nope::Thing", "Component", "nope", "sys:", "sys:x", "sys:::", "::", "sys::", "::Component", "", ":", "sox::SoxService", "byte", "sys::int" };
    for (int i=0; i<qs.length; ++i)
    {
      final String q = qs[i];
      out.println("T\t" + esc(q) + "\t" + res(new Call() { public String run() { Type t = schema.type(q); return t == null ? NULL : t.qname + "#" + t.kit.id + "/" + t.id; } }));
    }
    out.println("K\t" + schema.kit(-1) + "\t" + schema.kit(schema.kits.length) + "\t" + schema.kit("nope") + "\t" + schema.kit(0).type(-1) + "\t" + schema.kit(0).type(9999) + "\t" + schema.kit(0).type("Nope")
      + "\t" + schema.type("sys::Component").slot(-1) + "\t" + schema.type("sys::Component").slot(999) + "\t" + schema.type("sys::Component").slot("nope")
      + "\t" + res(new Call() { public String run() { return ""+schema.type("sys::Component").slot("nope", true); } })
      + "\t" + res(new Call() { public String run() { return ""+schema.type("sys::Component").slot("nope", false); } }));
    String[] bases = { "sys::Component", "sys::Service", "int", "sys::User", "sox::SoxService" };
    for (int i=0; i<bases.length; ++i)
    {
      Type[] ts = schema.allConcreteTypes(schema.type(bases[i]));
      StringBuilder s = new StringBuilder();
      for (int j=0; j<ts.length; ++j) { if (j > 0) s.append(','); s.append(ts[j]); }
      out.println("CONCRETE\t" + bases[i] + "\t" + ts.length + "\t" + s);
    }
    String[][] isa = { { "sox::SoxService", "sys::Service" }, { "sox::SoxService", "sys::Component" }, { "sys::Component", "sox::SoxService" }, { "int", "int" }, { "int", "bool" }, { "sys::User", "sys::Component" }, { "sys::Component", "sys::User" } };
    for (int i=0; i<isa.length; ++i)
    {
      Type a = schema.type(isa[i][0]), b = schema.type(isa[i][1]);
      if (a == null || b == null) throw new Exception("no such type: " + isa[i][0] + " " + isa[i][1]);
      out.println("IS\t" + isa[i][0] + "\t" + isa[i][1] + "\t" + a.is(b) + "\t" + a.equals(b) + "\t" + a.compareTo(b));
    }

    // schema IO
    ByteArrayOutputStream b1 = new ByteArrayOutputStream(); XWriter w1 = new XWriter(b1); schema.encodeXml(w1); w1.close();
    ByteArrayOutputStream b2 = new ByteArrayOutputStream(); XWriter w2 = new XWriter(b2); schema.encodeXml(w2, true); w2.close();
    final String x1 = new String(b1.toByteArray(), "UTF-8"), x2 = new String(b2.toByteArray(), "UTF-8");
    final Buf bb = new Buf(); schema.encodeBinary(bb);
    out.println("IO\t" + esc(x1) + "\t" + esc(x2) + "\t" + hex(bb)
      + "\t" + res(new Call() { public String run() throws Exception { return "" + (Schema.decodeXml(XParser.make("s.xml", new ByteArrayInputStream(x1.getBytes("UTF-8"))).parse()) == schema); } })
      + "\t" + res(new Call() { public String run() throws Exception { return "" + (Schema.decodeXml(XParser.make("s.xml", new ByteArrayInputStream(x2.getBytes("UTF-8"))).parse()) == schema); } })
      + "\t" + res(new Call() { public String run() throws Exception { Buf in = new Buf(bb.trim()); return "" + (Schema.decodeBinary(in) == schema) + ":" + in.pos; } }));

    // small schemas and failures
    String[] xs = {
      "<schema><kit name='sys' checksum='d3984c51'/></schema>",
      "<schema><kit name='sys'/></schema>",
      "<schema><kit name='sox'/><kit name='sys'/><kit name='inet'/></schema>",
      "<schema><kit name='sox' checksum='397a84dd'/><kit name='inet' checksum='25648ba7'/></schema>",
      "<schema></schema>",
      "<schema><kit name='sys' checksum='d3984c51'/><kit name='sys' checksum='d3984c51'/></schema>",
      "<schema><kit name='sys' checksum='d3984c51'/><kit name='sox' checksum='11111111'/></schema>",
      "<schema><kit name='sys' checksum='12345678'/><kit name='zzz' checksum='11111111'/><kit name='aaa' checksum='22222222'/></schema>",
      "<schema><kit name='sys' checksum='d3984c51'/><kit name='nosuchkit'/></schema>",
      "<schema><kit name='sys' checksum='d3984c51'/><kit name='sox' checksum='397a84dd'/></schema>",
      "<schema><kit name='sys' checksum='xyz'/></schema>",
      "<schema><kit checksum='d3984c51'/></schema>",
      "<schema><kit name='sys' checksum='d3984c51'/><kit name='foo'/></schema>",
      "<schema><kit name='sys' checksum='d3984c51'/><kit name='control' checksum='808b7db3'/><kit name='web' checksum='671fe803'/></schema>",
    };
    for (int i=0; i<xs.length; ++i)
    {
      final String x = xs[i];
      out.println("S\t" + esc(x) + "\t" + res(new Call() { public String run() throws Exception {
        Schema s = Schema.decodeXml(XParser.make("s.xml", new ByteArrayInputStream(x.getBytes("UTF-8"))).parse());
        int types = 0, slots = 0;
        for (int k=0; k<s.kits.length; ++k) { types += s.kits[k].types.length; for (int t=0; t<s.kits[k].types.length; ++t) slots += s.kits[k].types[t].slots.length; }
        return s.key + "|" + s.kits.length + "|" + types + "|" + slots;
      } }));
    }
    String[] bs = { "", "00", "0173797300d3984c51", "0173797300", "01737973", "02736f780039 7a84dd73797300d3984c51".replace(" ", ""), "0173c3a900d3984c51" };
    for (int i=0; i<bs.length; ++i)
    {
      final String b = bs[i];
      out.println("SB\t" + b + "\t" + res(new Call() { public String run() throws Exception { return Schema.decodeBinary(new Buf(unhex(b))).key; } }));
    }
    out.println("ME\t" + esc(new Schema.MissingKitManifestException(new KitPart("a", 1)).toString()) + "\t" + esc(new Schema.MissingKitManifestException(new KitPart[] { new KitPart("a", 1), new KitPart("b", -1) }).getMessage()));

    // sortKits
    String[][] sorts = { { "sys" }, { "b", "a", "sys" }, { "sox", "sys", "inet", "Web", "web", "a1", "a", "a10", "a2" }, { "b", "a" }, { "sys", "sys", "a" } };
    for (int i=0; i<sorts.length; ++i)
    {
      final KitPart[] ps = new KitPart[sorts[i].length];
      for (int j=0; j<ps.length; ++j) ps[j] = new KitPart(sorts[i][j], j);
      out.println("SORT\t" + TextUtil.join(sorts[i], ",") + "\t" + res(new Call() { public String run() { Schema.sortKits(ps); return TextUtil.join(ps, ","); } }));
    }

    // checkValue on every slot
    final Value[] vals = { null, Bool.TRUE, Bool.NULL, sedona.Byte.make(5), sedona.Short.make(300), Int.make(7), sedona.Long.make(9), sedona.Float.make(1.5f), sedona.Double.make(2.5),
      Str.make("hello"), Str.make(""), Str.make("0123456789012345678901234567890123456789012345678901234567890123456789"), Str.make("é"), Str.make("1234567"), Str.make("12345678"),
      new Buf(new byte[3]), new Buf(new byte[300]), new Buf() };
    StringBuilder vs = new StringBuilder("VALS");
    for (int i=0; i<vals.length; ++i) vs.append('\t').append(valStr(vals[i]));
    out.println(vs);
    for (int k=0; k<schema.kits.length; ++k)
      for (int t=0; t<schema.kits[k].types.length; ++t)
      {
        Type type = schema.kits[k].types[t];
        for (int s=0; s<type.slots.length; ++s)
        {
          final Slot slot = type.slots[s];
          if (slot.parent != type) continue;
          StringBuilder b = new StringBuilder();
          for (int i=0; i<vals.length; ++i) { if (i > 0) b.append(','); b.append(slot.checkValue(vals[i])); }
          out.println("CV\t" + type.qname + "\t" + slot.name + "\t" + b + "\t" + res(new Call() { public String run() { slot.assertValue(vals[1]); return "ok"; } }));
        }
      }
    // Type.is(Value)
    String[] prims = { "void", "bool", "byte", "short", "int", "long", "float", "double", "sys::Buf", "sys::Component", "sox::SoxService", "basicSchedule::DailySchedule" };
    for (int i=0; i<prims.length; ++i)
    {
      Type type = schema.type(prims[i]);
      StringBuilder b = new StringBuilder();
      for (int j=0; j<vals.length; ++j) b.append(type.is(vals[j]) ? 'T' : 'F');
      out.println("TV\t" + prims[i] + "\t" + b);
    }

    // components
    Type[] comps = schema.allConcreteTypes(schema.type("sys::Component"));
    for (int c=0; c<comps.length; ++c)
    {
      final Type type = comps[c];
      if (!type.kit.name.equals("sys") && c % 4 != 0) continue;
      final TestComp comp = new TestComp(type);
      out.println("COMP\t" + type.qname + "\t" + comp + "\t" + comp.path() + "\t" + (comp.slot("meta") == type.slot("meta")));
      for (int s=0; s<type.slots.length; ++s)
      {
        final Slot slot = type.slots[s];
        final String n = slot.name;
        out.println("G\t" + n + "\t" + valStr(comp.get(slot))
          + "\t" + res(new Call() { public String run() { return ""+comp.getBool(n); } })
          + "\t" + res(new Call() { public String run() { return ""+comp.getInt(n); } })
          + "\t" + res(new Call() { public String run() { return ""+comp.getLong(n); } })
          + "\t" + res(new Call() { public String run() { return ""+comp.getFloat(n); } })
          + "\t" + res(new Call() { public String run() { return ""+comp.getDouble(n); } })
          + "\t" + res(new Call() { public String run() { Buf b = comp.getBuf(n); return b == null ? NULL : b.toString(); } })
          + "\t" + res(new Call() { public String run() { return comp.getStr(n); } }));
        out.println("P\t" + n
          + "\t" + res(new Call() { public String run() { comp.setBool(n, true); return valStr(comp.get(n)); } })
          + "\t" + res(new Call() { public String run() { comp.setInt(n, 300); return valStr(comp.get(n)); } })
          + "\t" + res(new Call() { public String run() { comp.setInt(n, 77); return valStr(comp.get(n)); } })
          + "\t" + res(new Call() { public String run() { comp.setInt(n, -1); return valStr(comp.get(n)); } })
          + "\t" + res(new Call() { public String run() { comp.setLong(n, 1L << 40); return valStr(comp.get(n)); } })
          + "\t" + res(new Call() { public String run() { comp.setFloat(n, -0f); return valStr(comp.get(n)); } })
          + "\t" + res(new Call() { public String run() { comp.setDouble(n, java.lang.Double.NaN); return valStr(comp.get(n)); } })
          + "\t" + res(new Call() { public String run() { comp.setBuf(n, new Buf(new byte[] { 1, 2 })); return valStr(comp.get(n)); } })
          + "\t" + res(new Call() { public String run() { comp.setStr(n, "abc"); return valStr(comp.get(n)); } })
          + "\t" + res(new Call() { public String run() { comp.setStr(n, "0123456789012345678901234567890123456789012345678901234567890123456789"); return valStr(comp.get(n)); } })
          + "\t" + res(new Call() { public String run() { comp.set(n, null); return valStr(comp.get(n)); } }));
      }
      out.println("U\t" + res(new Call() { public String run() { return valStr(comp.get("nosuchslot")); } }) + "\t" + res(new Call() { public String run() { comp.setInt("nosuchslot", 1); return "ok"; } }));
    }
    Component.testMode = true;
    final TestComp tc = new TestComp(schema.type("sys::User"));
    out.println("TM\t" + res(new Call() { public String run() { tc.set("cred", Int.make(5)); return valStr(tc.get("cred")); } }) + "\t" + res(new Call() { public String run() { return ""+tc.getBuf("cred"); } }));
    Component.testMode = false;

    // names, links
    String[] cn = { "", "a", "A", "abcdefg", "abcdefgh", "a1", "1a", "_a", "a_", "a-b", "a b", "é", "aé", "Zz09_", "aaaaaaaaaaaa", "a.b", "a$" };
    for (int i=0; i<cn.length; ++i)
    {
      final String n = cn[i];
      out.println("CN\t" + esc(n) + "\t" + Component.checkName(n) + "\t" + res(new Call() { public String run() { Component.assertName(n); return "ok"; } }));
    }
    int[][] ls = { { 0, 0, 0, 0 }, { 1, 2, 3, 4 }, { 65535, 255, 65535, 255 }, { -1, -1, -1, -1 }, { 40000, 7, 123, 9 }, { 2147483647, 2147483647, 2147483647, 2147483647 } };
    for (int i=0; i<ls.length; ++i)
    {
      Link l = new Link(ls[i][0], ls[i][1], ls[i][2], ls[i][3]);
      out.println("LK\t" + ls[i][0] + "\t" + ls[i][1] + "\t" + ls[i][2] + "\t" + ls[i][3] + "\t" + l + "\t" + l.hashCode() + "\t" + l.equals(new Link(1, 2, 3, 4)));
    }
    Link l2 = new Link(new TestComp(schema.type("sys::User")), schema.type("sys::User").slots[1], new TestComp(schema.type("sys::App")), schema.type("sys::App").slots[3]);
    out.println("LC\t" + l2);

    // predefined ids
    String[] pn = { "void", "bool", "byte", "short", "int", "long", "float", "double", "sys::Buf", "str", "Buf", "sys::Str", "" };
    for (int i=0; i<pn.length; ++i)
    {
      final String n = pn[i];
      out.println("PI\t" + n + "\t" + res(new Call() { public String run() { return ""+Type.predefinedId(n); } }));
    }
    for (int i=-1; i<=10; ++i)
    {
      final int id = i;
      out.println("PN\t" + id + "\t" + res(new Call() { public String run() { return Type.predefinedName(id); } }) + "\t" + Type.isPrimitive(id));
    }
    out.println("PN\t101\t" + Type.predefinedName(101) + "\t" + Type.isPrimitive(101));
    out.close();
  }

//////////////////////////////////////////////////////////////////////////
// Platform
//////////////////////////////////////////////////////////////////////////

  static String pm(PlatformManifest m) throws Exception
  {
    if (m == null) return NULL;
    StringBuilder s = new StringBuilder();
    s.append(m.id).append('|').append(m.vendor).append('|').append(m.endian).append('|').append(m.armDouble).append('|').append(m.refSize).append('|').append(m.blockSize)
     .append('|').append(m.debug).append('|').append(m.test).append('|').append(m.nativeKits.length).append('|').append(m.nativeMethods.length)
     .append('|').append(TextUtil.join(m.nativeKits, ",")).append('|').append(TextUtil.join(m.getSchemes(), ","));
    for (int i=0; i<m.nativeMethods.length && i<3; ++i) s.append('|').append(m.nativeMethods[i].qname).append('=').append(m.nativeMethods[i].nativeId);
    return s.toString();
  }

  static byte[] encode(PlatformManifest m) throws Exception
  {
    ByteArrayOutputStream bout = new ByteArrayOutputStream();
    XWriter w = new XWriter(bout);
    m.encodeXml(w);
    w.close();
    return bout.toByteArray();
  }

  static void tree(List<String> acc, File base, File dir) throws Exception
  {
    File[] fs = dir.listFiles();
    for (int i=0; i<fs.length; ++i)
    {
      String rel = fs[i].getPath().substring(base.getPath().length()+1).replace(File.separatorChar, '/');
      if (fs[i].isDirectory()) { acc.add(rel + "/"); tree(acc, base, fs[i]); }
      else acc.add(rel + "=" + crc(readAll(fs[i])));
    }
  }

  static String tree(File dir) throws Exception
  {
    List<String> acc = new ArrayList<String>();
    tree(acc, dir, dir);
    Collections.sort(acc);
    return TextUtil.join(acc.toArray(), ",");
  }

  static void platform(final File root, final File home, final File outDir) throws Exception
  {
    PrintWriter out = open(outDir, "core_platform.txt");
    final PlatformDb db = PlatformDb.db();
    out.println("DIR\t" + rel(home, PlatformDb.dbDir));

    // every platform manifest in the repo
    String[] files = { "platforms/db/tridium/generic/unix/1.2.29/.par/platformManifest.xml" };
    for (int i=0; i<files.length; ++i)
    {
      byte[] xml = readAll(new File(root, files[i]));
      PlatformManifest m = PlatformManifest.decodeXml(XParser.make("pm.xml", new ByteArrayInputStream(xml)).parse());
      byte[] re = encode(m);
      out.println("FILE\t" + files[i] + "\t" + crc(xml) + "\t" + crc(re) + "\t" + re.length + "\t" + (Arrays.equals(xml, re) ? "SAME" : "DIFF") + "\t" + esc(pm(m)) + "\t" + esc(new String(re, "UTF-8")));
    }

    String[] xs = {
      "<platformManifest vendor='Acme' endian='big' blockSize='8' refSize='4' armDouble='true' debug='false' test='false'><natives/></platformManifest>",
      "<platformManifest platformId='acme-x-1' vendor='Acme' endian='big' blockSize='8' refSize='4' armDouble='true' debug='false' test='true'><natives><nativeKit depend='sys 1.0 , 0x12'/><nativeMethod qname='a::B.c' id='1::2'/><junk/></natives>"
        + "<manifestIncludes><schemes><scheme id='basic' x='1'><p a='b'>text &amp; more</p></scheme><scheme id='digest'/></schemes><other attr='v'/></manifestIncludes></platformManifest>",
      "<platformManifest platformId='acme-x-1' vendor='Acme' endian='big' blockSize='8' refSize='4' armDouble='true' debug='false' test='true'><natives/><manifestIncludes/></platformManifest>",
      "<platformManifest platformId='acme-x-1' vendor='Acme' endian='big' blockSize='8' refSize='4' armDouble='true' debug='false' test='true'><natives/><manifestIncludes><schemes><scheme/></schemes></manifestIncludes></platformManifest>",
      "<other/>", "<platformManifest/>", "<platformManifest vendor='A'/>", "<platformManifest vendor='A' endian='e'/>", "<platformManifest vendor='A' endian='e' blockSize='x'/>",
      "<platformManifest vendor='A' endian='e' blockSize='1' refSize='1' armDouble='x' debug='false' test='false'><natives/></platformManifest>",
      "<platformManifest vendor='A' endian='e' blockSize='1' refSize='1' armDouble='true' debug='false' test='false'/>",
      "<platformManifest vendor='A' endian='e' blockSize='1' refSize='1' armDouble='true' debug='false' test='false'><natives><nativeKit depend='bad'/></natives></platformManifest>",
      "<platformManifest vendor='A' endian='e' blockSize='1' refSize='1' armDouble='true' debug='false' test='false'><natives><nativeKit/></natives></platformManifest>",
      "<platformManifest vendor='A' endian='e' blockSize='1' refSize='1' armDouble='true' debug='false' test='false'><natives><nativeMethod qname='q'/></natives></platformManifest>",
    };
    for (int i=0; i<xs.length; ++i)
    {
      final String x = xs[i];
      out.println("X\t" + esc(x) + "\t" + res(new Call() { public String run() throws Exception { return pm(PlatformManifest.decodeXml(XParser.make("t.xml", new ByteArrayInputStream(x.getBytes("UTF-8"))).parse())); } })
        + "\t" + res(new Call() { public String run() throws Exception { return new String(encode(PlatformManifest.decodeXml(XParser.make("t.xml", new ByteArrayInputStream(x.getBytes("UTF-8"))).parse())), "UTF-8"); } })
        + "\t" + res(new Call() { public String run() throws Exception { PlatformManifest m = PlatformManifest.decodeXml(XParser.make("t.xml", new ByteArrayInputStream(x.getBytes("UTF-8"))).parse());
            XElem e = m.getSchemeElem("basic"); return m.implementsScheme("basic") + "|" + m.implementsScheme("nope") + "|" + (e == null ? NULL : e.toString()) + "|" + m.getSchemeElem("nope"); } }));
    }
    out.println("NEW\t" + esc(pm(new PlatformManifest())) + "\t" + esc(new String(encode(new PlatformManifest("acme-new")), "UTF-8")));

    // validate
    String[][] vs = { { null, null }, { "acme-x", null }, { null, "Acme" }, { "acme-x", "Acme" }, { "Acme-x", "Acme" }, { "acme", "Acme" }, { "acmex-1", "Acme" }, { "acme-x", "Ac me" }, { "acme-x", "" }, { "-x", "" },
      { "tridium-generic-unix-1.2.29", "Tridium" }, { "a-" + "x".repeat(125), "A" }, { "a-" + "x".repeat(126), "A" }, { "a1-x", "A1" }, { "a_b-x", "A_b" }, { "1a-x", "1a" } };
    for (int i=0; i<vs.length; ++i)
    {
      final PlatformManifest m = new PlatformManifest(vs[i][0]);
      m.vendor = vs[i][1];
      out.println("VAL\t" + esc(vs[i][0]) + "\t" + esc(vs[i][1]) + "\t" + res(new Call() { public String run() throws Exception { PlatformManifest.validate(m); return "ok"; } }));
    }
    out.println("VAL0\t" + res(new Call() { public String run() throws Exception { PlatformManifest.validate(null); return "ok"; } }));

    // database
    out.println("LIST\t" + TextUtil.join(db.list(), ","));
    String[] ids = { "tridium-generic-unix-1.2.29", "tridium-generic-unix-1.2.29-extra", "tridium-generic-unix-1.2", "tridium-generic-unix", "tridium-generic-win32", "tridium", "nope", "", "tridium-generic-unix-1.2.29-a-b-c", "-" };
    for (int i=0; i<ids.length; ++i)
    {
      final String id = ids[i];
      out.println("LOAD\t" + esc(id) + "\t" + res(new Call() { public String run() throws Exception { return pm(db.load(id)); } })
        + "\t" + res(new Call() { public String run() throws Exception { return pm(db.loadExact(id)); } })
        + "\t" + res(new Call() { public String run() throws Exception { PlatformDb.DbVm vm = db.getVm(id); return vm == null ? NULL : vm.id() + "|" + vm.name(); } }));
    }
    final File tmp = new File(home, "tmp");
    tmp.mkdirs();
    out.println("COPY\t" + res(new Call() { public String run() throws Exception { File f = db.getVm("tridium-generic-unix-1.2.29").copyTo(tmp); return f.getName() + "|" + crc(readAll(f)); } }));

    // install from a manifest
    final PlatformManifest nm = PlatformManifest.decodeXml(XParser.make("t.xml", new ByteArrayInputStream(xs[1].getBytes("UTF-8"))).parse());
    out.println("INST\t" + res(new Call() { public String run() throws Exception { db.install(nm); return TextUtil.join(db.list(), ",") + "|" + tree(new File(PlatformDb.dbDir, "acme")); } })
      + "\t" + res(new Call() { public String run() throws Exception { return pm(db.load("acme-x-1-and-more")); } })
      + "\t" + res(new Call() { public String run() throws Exception { return ""+db.getVm("acme-x-1"); } }));
    String[][] bad = { { null, "Acme" }, { "acme-y", null }, { "other-y", "Acme" } };
    for (int i=0; i<bad.length; ++i)
    {
      final PlatformManifest m = new PlatformManifest(bad[i][0]);
      m.vendor = bad[i][1];
      out.println("INSTBAD\t" + esc(bad[i][0]) + "\t" + esc(bad[i][1]) + "\t" + res(new Call() { public String run() throws Exception { db.install(m); return "ok"; } }));
    }

    // a PAR zip: install from a stream and from a file
    ByteArrayOutputStream bout = new ByteArrayOutputStream();
    ZipOutputStream zout = new ZipOutputStream(bout);
    zout.putNextEntry(new ZipEntry("docs/readme.txt")); zout.write("read me".getBytes()); zout.closeEntry();
    zout.putNextEntry(new ZipEntry("platformManifest.xml")); zout.write(xs[1].replace("acme-x-1", "acme-zip-2.0").getBytes("UTF-8")); zout.closeEntry();
    zout.putNextEntry(new ZipEntry("emptydir/")); zout.closeEntry();
    zout.putNextEntry(new ZipEntry("/svm/svm.bin")); zout.write(new byte[] { 0, 1, 2, 3, 4, 5, 6, 7 }); zout.closeEntry();
    zout.putNextEntry(new ZipEntry("svm/notes.xml")); zout.write("<notes/>".getBytes()); zout.closeEntry();
    zout.putNextEntry(new ZipEntry("a/b/c/deep.txt")); zout.write(new byte[5000]); zout.closeEntry();
    zout.close();
    final byte[] par = bout.toByteArray();
    Files.write(new File(outDir, "core_platform_par.zip").toPath(), par);
    out.println("ZIN\t" + res(new Call() { public String run() throws Exception { db.install(new ZipInputStream(new ByteArrayInputStream(par))); return TextUtil.join(db.list(), ",") + "|" + tree(new File(PlatformDb.dbDir, "acme/zip")); } })
      + "\t" + res(new Call() { public String run() throws Exception { PlatformDb.DbVm vm = db.getVm("acme-zip-2.0"); return vm.id() + "|" + vm.name(); } }));
    out.println("ZINBAD\t" + res(new Call() { public String run() throws Exception { db.install(new ZipInputStream(new ByteArrayInputStream("not a zip".getBytes()))); return "ok"; } })
      + "\t" + res(new Call() { public String run() throws Exception { db.install(new ZipInputStream(new FileInputStream(new File(outDir, "core_manifests.zip")))); return "ok"; } }));
    final File parFile = new File(tmp, "acme.par");
    Files.write(parFile.toPath(), par);
    FileUtil.delete(new File(PlatformDb.dbDir, "acme/zip"), null);
    out.println("PAR\t" + res(new Call() { public String run() throws Exception { ParFile p = new ParFile(parFile); String m = pm(p.getPlatformManifest()); db.install(p); p.close(); return m + "|" + TextUtil.join(db.list(), ",") + "|" + tree(new File(PlatformDb.dbDir, "acme/zip")); } }));
    final File noManifest = new File(outDir, "core_manifests.zip");
    PrintStream savedErr = System.err;
    System.setErr(new PrintStream(new ByteArrayOutputStream()));
    out.println("PARBAD\t" + res(new Call() { public String run() throws Exception { ParFile p = new ParFile(noManifest); String m = pm(p.getPlatformManifest()); try { db.install(p); } finally { p.close(); } return m; } }));
    System.setErr(savedErr);

    // extract
    final File ext = new File(tmp, "extracted");
    out.println("EXT\t" + res(new Call() { public String run() throws Exception { db.extract("acme-zip-2.0", ext); return tree(ext); } })
      + "\t" + res(new Call() { public String run() throws Exception { db.extract("acme-zip", ext); return "ok"; } })
      + "\t" + res(new Call() { public String run() throws Exception { db.extract("nope-1", ext); return "ok"; } }));
    final File outPar = new File(tmp, "deep/dir/out.par");
    out.println("EXTPAR\t" + res(new Call() { public String run() throws Exception {
        db.extractPar("acme-zip-2.0", outPar);
        ZipFile z = new ZipFile(outPar);
        List<String> acc = new ArrayList<String>();
        for (Enumeration e = z.entries(); e.hasMoreElements(); ) { ZipEntry ze = (ZipEntry)e.nextElement(); acc.add(ze.getName() + "=" + crc(readAll(z.getInputStream(ze)))); }
        z.close();
        Collections.sort(acc);
        return TextUtil.join(acc.toArray(), ",");
      } })
      + "\t" + res(new Call() { public String run() throws Exception { db.extractPar("nope-1", outPar); return "ok"; } }));
    out.close();
  }

  public static void main(String[] args) throws Exception
  {
    File root = new File(args[0]).getCanonicalFile();
    File outDir = new File(args[1]);
    File home = new File(System.getProperty("sedona.home"));
    fixture(root, home);
    home = home.getCanonicalFile();
    HOME = home.getPath();
    outDir.mkdirs();
    values(outDir);
    depend(outDir);
    facets(outDir);
    manifests(root, outDir);
    zipUtil(root, outDir);
    kitDb(home, outDir);
    schema(root, home, outDir);
    platform(root, home, outDir);
    System.out.println("done; java.version=" + System.getProperty("java.version") + " tz=" + TimeZone.getDefault().getID());
  }
}
