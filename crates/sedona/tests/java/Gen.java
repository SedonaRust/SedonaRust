import java.io.*;
import java.nio.charset.StandardCharsets;
import java.text.SimpleDateFormat;
import java.util.*;
import sedona.Buf;
import sedona.util.*;
import sedona.xml.*;

/**
 * Differential test data generator for the Rust port of sedona.util / sedona.xml / sedona.Buf.
 * Runs the ORIGINAL classes from sedona.jar and records their behaviour.
 *
 * usage: java -Duser.timezone=UTC -Duser.language=en -Duser.country=US -cp sedona.jar:. Gen <repoRoot> <outDir> <xmlFileList>
 */
public class Gen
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

  interface Call { String run() throws Exception; }

  /** "=" + result or "!" + exception toString */
  static String res(Call c)
  {
    try { return "=" + esc(c.run()); }
    catch (Throwable e) { return "!" + esc(e.toString()); }
  }

  static String arr(String[] a)
  {
    StringBuilder s = new StringBuilder();
    s.append(a.length);
    for (int i=0; i<a.length; ++i) s.append('\t').append(esc(a[i]));
    return s.toString();
  }

////////////////////////////////////////////////////////////////
// XML
////////////////////////////////////////////////////////////////

  static void dump(XElem e, int depth, PrintWriter out)
  {
    out.println("E\t" + depth + "\t" + esc(e.qname()) + "\t" + esc(e.name()) + "\t" + esc(e.prefix()) + "\t" + esc(e.uri())
      + "\t" + e.line() + "\t" + e.attrSize() + "\t" + e.contentSize());
    out.println("S\t" + esc(e.toString()));
    for (int i=0; i<e.attrSize(); ++i)
    {
      XNs ns = e.attrNs(i);
      out.println("A\t" + esc(e.attrName(i)) + "\t" + esc(ns == null ? null : ns.prefix()) + "\t" + esc(ns == null ? null : ns.uri()) + "\t" + esc(e.attrValue(i)));
    }
    for (int i=0; i<e.contentSize(); ++i)
    {
      XContent c = e.content(i);
      if (c instanceof XElem) dump((XElem)c, depth+1, out);
      else
      {
        XText t = (XText)c;
        out.println("T\t" + t.isCDATA() + "\t" + t.length() + "\t" + esc(t.string()));
      }
    }
  }

  static byte[] write(XElem e)
  {
    ByteArrayOutputStream bout = new ByteArrayOutputStream();
    XWriter w = new XWriter(bout);
    e.write(w);
    w.flush();
    return bout.toByteArray();
  }

  static String exStr(Throwable e)
  {
    String loc = NULL;
    if (e instanceof XException && ((XException)e).location != null) loc = ((XException)e).location.toString();
    return esc(e.getClass().getName()) + "\t" + esc(e.getMessage()) + "\t" + esc(loc);
  }

  static void xmlFiles(File root, File outDir, File list) throws Exception
  {
    File dir = new File(outDir, "xml");
    dir.mkdirs();
    BufferedReader in = new BufferedReader(new FileReader(list));
    PrintWriter index = new PrintWriter(new OutputStreamWriter(new FileOutputStream(new File(outDir, "xml_files.txt")), "UTF-8"));
    String path;
    while ((path = in.readLine()) != null)
    {
      path = path.trim();
      if (path.length() == 0) continue;
      String mangled = path.replace('/', '^');
      // parse with the path as file name so locations are machine independent
      byte[] bytes = java.nio.file.Files.readAllBytes(new File(root, path).toPath());
      XParser p = XParser.make(path, new ByteArrayInputStream(bytes));
      XElem e = p.parse();
      PrintWriter out = new PrintWriter(new OutputStreamWriter(new FileOutputStream(new File(dir, mangled + ".dump")), "UTF-8"));
      out.println("P\t" + p.getEncoding() + "\t" + p.isZipped());
      dump(e, 0, out);
      out.close();
      FileOutputStream fout = new FileOutputStream(new File(dir, mangled + ".out"));
      fout.write(write(e));
      fout.close();
      index.println(path);
    }
    index.close();
  }

  static List<byte[]> xmlCases() throws Exception
  {
    List<byte[]> cases = new ArrayList<byte[]>();
    String[] strs =
    {
      "", " ", "  \n ", "text", "<a>", "<a/>", "<a></a>", "<a><b></a>", "<a></b>", "<a x=1/>", "<a x/>", "<a x='1'y='2'/>",
      "<a/ >", "<a>&foo;</a>", "<a>&#zz;</a>", "<a>&#xzz;</a>", "<a x='<'/>", "<p:a/>", "<a p:x='1'/>",
      "<!-- a -- b --><a/>", "<!-x--><a/>", "<!ELEMENT><a/>", "<![CDATA x]]><a/>", "<!DOCTIPE><a/>", "</a>", "< a/>",
      "<a></a x>", "<a>😀</a>", "<a>é€</a>", "<a é='€'/>", "<élément/>",
      "<?xml version='1.0'?>\n<!-- c -->\n<root a='1' b=\"two\">\n  <kid/>\n  <kid x='y'>text &amp; more</kid>\n</root>\n",
      "<r a='&lt;&gt;&amp;&quot;&apos;&#65;&#x42;&#x20ac;'> x <![CDATA[<raw> & ]]]]> y<k/>z\r\nw\rv</r>",
      "<r>&#x10041;&#x;</r>", "<r>&#;</r>", "<r>&#65</r>", "<r>&;x;</r>", "<r>&lt</r>", "<r>&#xD800;&#xDC00;</r>", "<r>&#x1F600;</r>",
      "<r>&#55357;&#56832;</r>", "<r a='&#xd83d;&#xde00;'/>", "<r>&#x0;</r>", "<r>&#9;&#10;&#13;</r>", "<r>&#x7f;&#x80;&#xff;&#xfffe;</r>",
      "<a:root xmlns:a='urn:a' xmlns='urn:d' a:x='1' y='2' xml:lang='en'><kid/><a:kid/><z xmlns=''><q/></z><kid2/></a:root>",
      "<a xmlns='x' xmlns='y'><b/></a>", "<a xmlns='x' xmlns='y'><b xmlns:q='z'/></a>", "<p:a xmlns:p='u' xmlns:q='u'></q:a>",
      "<p:a xmlns:p='u'><p:b xmlns:p='v'/></p:a>", "<p:a xmlns:p='u'><p:b xmlns:p='v'></p:b><p:c/></p:a>",
      "<a xmlns:p='u'><b p:x='1' XML:space='preserve' xmlns:q='w' q:y='2'/></a>", "<a xmlns:p=''><p:b/></a>", "<xmlns:a xmlns:xmlns='u'/>",
      "<a xmlns=''><b xmlns='u'><c/></b><d/></a>", "<a xmlns='u'><b xmlns=''><c/></b><d/></a>", "<a:b:c xmlns:a='u'/>", "<a x:='1'/>", "<:a/>", "<a :x='1'/>",
      "<a>\n <b x='1'/>t<c>u</c>\n</a>", "<a><b><c/></b><d/></a>", "<a/><b/>", "<a/>trailing", "<a/>  \n", "lead<a/>", "<a/><!-- c -->", "<a/></a>",
      "<a\rb='1'/>", "<a\r\nb='1'/>", "<a\nb='1'/>", "<a b='1'\r/>", "<a>x\r</a>", "<a>\r\rx</a>", "<a>x\r\r\ny</a>", "<a b='x\ry\r\nz\nw\tv'/>", "<a\r>", "<a>\r",
      "<a b = '1' c\t=\n\"2\"  />", "<a b=''/>", "<a b='\"' c=\"'\"/>", "<a b='1' b='2'/>", "<a  >t</a  >", "<a>t</ a>", "<a>t</a", "<a", "<a b", "<a b=", "<a b='", "<a b='1'", "<a b='1' ",
      "<a><![CDATA[]]></a>", "<a><![CDATA[x]]]></a>", "<a><![CDATA[x]]", "<a><![CDATA[ a ]] b ]]></a>", "<a>x<![CDATA[y]]>z</a>", "<a><![CDATA[\r\n\t]]></a>",
      "<a><!-- c --></a>", "<a><!----></a>", "<a><!---></a>", "<a><!-- c", "<a>x<!-- c -->y</a>", "<a> <!-- c --> </a>",
      "<a><?pi?></a>", "<a><?pi ? > ?></a>", "<a><?pi", "<?xml?><a/>", "<?><a/>",
      "<!DOCTYPE a><a/>", "<!DOCTYPE a [ <!ELEMENT a (b)> ]><a/>", "<!DOCTYPE a [ <!ENTITY x \">\"> ]><a/>", "<!DOCTYPE a", "<!D", "<!",
      "<a>&amp;&amp;</a>", "<a> &lt; </a>", "<a>&#x20;</a>", "<a>&#32;&#x9;</a>", "<a>   </a>", "<a> x </a>", "<a>x<b/> </a>", "<a> <b/>x</a>", "<a>1<b/>2<b/>3</a>",
      "<a>]]></a>", "<a>></a>", "<a>\"'</a>", "<a b='a>b'/>", "<a b='&amp;amp;'/>", "<a b='x' c='&#x41;&#66;' d='&apos;'/>",
      "<a-b.c_d1 e-f.g_h2='v'/>", "<1a/>", "<-a/>", "<.a/>", "<a 1b='2'/>", "<a b$='2'/>", "<a$/>", "<a b='1' / >", "<a//>", "<a/></a>",
      "<A><a/></A>", "<a></A>", "<abc></abd>", "<abc></ab>", "<a><b/></a></a>", "<a>\n<b>\n</c>\n</a>", "\n\n<a>\n\n<b>\n</a>",
      "<a>&", "<a>&#", "<a>&#x", "<a>&#x4", "<a>&l", "<a b='&", "<a b='&#1", "<a b='&l",
      "﻿<a/>", "<a>﻿</a>", "<a> </a>", "<a> </a>", "<中文 属性='值'>文本</中文>",
      "<sedonaApp>\n<schema>\n  <kit name=\"sys\" checksum=\"d3984c0f\"/>\n</schema>\n<app>\n  <prop name=\"appName\" val=\"demo\"/>\n  <comp name=\"service\" type=\"sys::Folder\" id=\"1\">\n  </comp>\n</app>\n<links>\n</links>\n</sedonaApp>\n",
    };
    for (int i=0; i<strs.length; ++i) cases.add(strs[i].getBytes(StandardCharsets.UTF_8));

    // deep nesting: the parser's stack holds 256 elements
    for (int n : new int[] { 255, 256, 257 })
    {
      StringBuilder s = new StringBuilder();
      for (int i=0; i<n; ++i) s.append("<a>");
      for (int i=0; i<n; ++i) s.append("</a>");
      cases.add(s.toString().getBytes(StandardCharsets.UTF_8));
    }

    // byte level
    cases.add(new byte[] { (byte)0xEF, (byte)0xBB, (byte)0xBF, '<', 'a', '/', '>' });
    cases.add(new byte[] { (byte)0xEF, (byte)0xBB, '<', 'a', '/', '>' });
    cases.add(new byte[] { '<', 'a', '>', (byte)0xC3, '<', '/', 'a', '>' });
    cases.add(new byte[] { '<', 'a', '>', (byte)0xC3 });
    cases.add(new byte[] { '<', 'a', '>', (byte)0xE2, (byte)0x82 });
    cases.add(new byte[] { '<', 'a', '>', (byte)0xE2, (byte)0x82, (byte)0xAC, '<', '/', 'a', '>' });
    cases.add(new byte[] { '<', 'a', '>', (byte)0x80, '<', '/', 'a', '>' });
    cases.add(new byte[] { '<', 'a', '>', (byte)0xF0, (byte)0x9F, (byte)0x98, (byte)0x80, '<', '/', 'a', '>' });
    cases.add(new byte[] { '<', 'a', '>', (byte)0xC0, (byte)0x80, '<', '/', 'a', '>' });
    cases.add(new byte[] { '<', 'a', '>', (byte)0xED, (byte)0xA0, (byte)0x80, '<', '/', 'a', '>' });
    cases.add(new byte[] { '<', 'a', '>', 0, '<', '/', 'a', '>' });
    cases.add(new byte[] { (byte)0xFE, (byte)0xFF });
    cases.add(new byte[] { (byte)0xFF, (byte)0xFE });
    cases.add(new byte[] { (byte)0xFE });
    cases.add(new byte[] { 'P', 'K', 3 });
    cases.add("﻿<a x='é'>€😀\r\n</a>".getBytes("UTF-16BE"));
    cases.add("﻿<a x='é'>€😀\r\n</a>".getBytes("UTF-16LE"));
    byte[] be = "﻿<a>t</a>".getBytes("UTF-16BE");
    cases.add(Arrays.copyOf(be, be.length - 1));
    cases.add(Arrays.copyOf(be, be.length - 3));
    cases.add("<a>no bom</a>".getBytes("UTF-16BE"));

    // zipped documents written by the original XWriter
    for (String doc : new String[] { "<a x='1'>\n <b>text</b>\n</a>\n", "", "﻿<z/>", "not xml" })
    {
      ByteArrayOutputStream bout = new ByteArrayOutputStream();
      XWriter w = new XWriter(bout);
      w.setZipped(true);
      w.w(doc);
      w.close();
      cases.add(bout.toByteArray());
    }
    return cases;
  }

  static void xmlCasesOut(File outDir) throws Exception
  {
    PrintWriter out = new PrintWriter(new OutputStreamWriter(new FileOutputStream(new File(outDir, "xml_cases.txt")), "UTF-8"));
    for (byte[] bytes : xmlCases())
    {
      out.println("CASE\t" + hex(bytes));

      // pull API trace
      try
      {
        XParser p = XParser.make("case.xml", new ByteArrayInputStream(bytes));
        while (true)
        {
          int t = p.next();
          String extra = "";
          if (t == XParser.ELEM_START || t == XParser.ELEM_END) extra = "\t" + esc(p.elem().toString());
          if (t == XParser.TEXT) extra = "\t" + p.text().isCDATA() + "\t" + esc(p.text().string());
          out.println("N\t" + t + "\t" + p.depth() + "\t" + p.line() + "\t" + p.column() + extra);
          if (t == XParser.EOF) break;
        }
      }
      catch (Throwable e)
      {
        out.println("NX\t" + exStr(e));
      }

      // tree
      try
      {
        XParser p = XParser.make("case.xml", new ByteArrayInputStream(bytes));
        XElem e = p.parse();
        out.println("OK\t" + p.getEncoding() + "\t" + p.isZipped());
        dump(e, 0, out);
        out.println("W\t" + hex(write(e)));
      }
      catch (Throwable e)
      {
        out.println("X\t" + exStr(e));
      }
    }
    out.close();
  }

////////////////////////////////////////////////////////////////
// Floats
////////////////////////////////////////////////////////////////

  static String pf(String s)
  {
    try { return "=" + String.format("%08x", Float.floatToRawIntBits(Float.parseFloat(s))); }
    catch (Throwable e) { return "!" + esc(e.toString()); }
  }

  static String pd(String s)
  {
    try { return "=" + String.format("%016x", Double.doubleToRawLongBits(Double.parseDouble(s))); }
    catch (Throwable e) { return "!" + esc(e.toString()); }
  }

  static void floats(File outDir) throws Exception
  {
    PrintWriter out = new PrintWriter(new OutputStreamWriter(new FileOutputStream(new File(outDir, "java_float.txt")), "UTF-8"));
    Random r = new Random(20261201L);
    LinkedHashSet<Integer> fbits = new LinkedHashSet<Integer>();
    LinkedHashSet<Long> dbits = new LinkedHashSet<Long>();

    float[] fs = { 0f, -0f, 1f, -1f, Float.NaN, Float.POSITIVE_INFINITY, Float.NEGATIVE_INFINITY, Float.MIN_VALUE, Float.MAX_VALUE, Float.MIN_NORMAL,
      0.1f, 0.2f, 0.3f, 0.5f, 1.5f, 2.5f, 3.14159265f, 100f, 1000f, 1e-3f, 9.999e-4f, 1e7f, 9999999f, 1.0E10f, 123456.79f, 1e-5f, 1e-10f, 16777216f, 16777217f, 0.001f, 0.0011f, 0.00099f,
      1.17549435e-38f, 3.4028235e38f, 8.5f, 0.75f, 72.0f, 98.6f, -459.67f, 1e23f, 2e23f, 5e-45f, 1e-44f, 33554432f, 1.0E9f, 4.2f, 0.01f, 0.0001f };
    for (float f : fs) fbits.add(Float.floatToRawIntBits(f));
    double[] ds = { 0d, -0d, 1d, -1d, Double.NaN, Double.POSITIVE_INFINITY, Double.NEGATIVE_INFINITY, Double.MIN_VALUE, Double.MAX_VALUE, Double.MIN_NORMAL,
      0.1, 0.2, 0.1+0.2, 0.5, 1.5, Math.PI, Math.E, 100, 1000, 1e-3, 9.999e-4, 1e7, 9999999, 1e10, 1234567.125, 1e-5, 1e23, 2e23, 9007199254740992d, 9007199254740993d, 1e21, 1e22, 5e-324, 1e-323,
      1.7976931348623157E308, 2.2250738585072014E-308, -123.456e-20, 4.35, 0.3, 2.675, 1e100, 1e-100, 0.001, 0.00099999, 123456789012345678d, 4.9e-324, 2e-323 };
    for (double d : ds) dbits.add(Double.doubleToRawLongBits(d));

    // powers of ten and of two with their neighbours (the hard cases for shortest printing)
    for (int e=-46; e<=39; ++e)
    {
      float f = Float.parseFloat("1e" + e);
      fbits.add(Float.floatToRawIntBits(f)); fbits.add(Float.floatToRawIntBits(Math.nextUp(f))); fbits.add(Float.floatToRawIntBits(Math.nextDown(f)));
      for (int m=2; m<=9; ++m) fbits.add(Float.floatToRawIntBits(Float.parseFloat(m + "e" + e)));
    }
    for (int e=-149; e<=127; ++e)
    {
      float f = (float)Math.scalb(1.0, e);
      fbits.add(Float.floatToRawIntBits(f)); fbits.add(Float.floatToRawIntBits(Math.nextUp(f))); fbits.add(Float.floatToRawIntBits(Math.nextDown(f)));
    }
    for (int e=-325; e<=309; ++e)
    {
      double d = Double.parseDouble("1e" + e);
      dbits.add(Double.doubleToRawLongBits(d)); dbits.add(Double.doubleToRawLongBits(Math.nextUp(d))); dbits.add(Double.doubleToRawLongBits(Math.nextDown(d)));
      for (int m=2; m<=9; ++m) dbits.add(Double.doubleToRawLongBits(Double.parseDouble(m + "e" + e)));
    }
    for (int e=-1074; e<=1023; ++e)
    {
      double d = Math.scalb(1.0, e);
      dbits.add(Double.doubleToRawLongBits(d)); dbits.add(Double.doubleToRawLongBits(Math.nextUp(d))); dbits.add(Double.doubleToRawLongBits(Math.nextDown(d)));
    }
    // small subnormals, integers, short decimals
    for (int i=1; i<=64; ++i) { fbits.add(i); dbits.add((long)i); }
    for (int i=0; i<300; ++i)
    {
      int n = r.nextInt(2000000) - 1000000;
      fbits.add(Float.floatToRawIntBits((float)n)); dbits.add(Double.doubleToRawLongBits((double)n));
      fbits.add(Float.floatToRawIntBits(n / 100f)); dbits.add(Double.doubleToRawLongBits(n / 1000.0));
    }
    // random bit patterns
    for (int i=0; i<2500; ++i) fbits.add(r.nextInt());
    for (int i=0; i<2500; ++i) dbits.add(r.nextLong());

    for (int b : fbits)
    {
      String s = Float.toString(Float.intBitsToFloat(b));
      out.println("F\t" + String.format("%08x", b) + "\t" + s);
    }
    for (long b : dbits)
    {
      String s = Double.toString(Double.longBitsToDouble(b));
      out.println("D\t" + String.format("%016x", b) + "\t" + s);
    }

    // parsing
    LinkedHashSet<String> ps = new LinkedHashSet<String>();
    String[] fixed = { "", " ", ".", "+", "-", "1e", "1e+", "1e-", "1.2.3", "nan", "NaN", "+NaN", "-NaN", "NaNf", "NaN ", " NaN", "inf", "infinity", "Infinity", "-Infinity", "+Infinity", "Infinityf", "INFINITY",
      "1 2", "1ff", "1f", "1F", "1d", "1D", "1fd", "1L", "0x", "0x1", "0x.p1", "0x1p", "0x1p+", "0x1p0", "0x1.8p1", "-0X.8P1", "0x1.p-1", "0x1.fffffffffffffp1023", "0x1p1024", "0x1p-1074", "0x1p-1075",
      "0x1.8p-1075", "0x1.0000000000001p-1075", "0x1.fffffep127", "0x1.ffffffp127", "0x1.fffffefp127", "0x1p-149f", "0x1p-150", "0x1.000001p-150", "0x1.000001p0", "0x1.000003p0", "0x1.0000010000000000000000000001p0",
      "0x1.00000000000008p0", "0x1.000000000000080000000001p0", "0x1.00000000000018p0", "0x0p0", "-0x0p0", "0x0.0p0", "0x00001p0", "0xABCDEF.abcdefp-10", "0x1p99999999999", "0x1p-99999999999", "0x1p1d", "0x1p1F", "0x1.2.3p1", "0x1 p1", "0xgp1", "0x1p1x",
      "abc", "1_0", "--1", "+-1", "1e5", "1E5", "1e+5", "1e-5", "1.e5", ".5e5", ".e5", "e5", "1e5.0", "1e5f", "1e5 ", "\t1.5\n", "\u00001.5\u0001", " 1.5", "1.5 ", "1,5", "1.5.", "..5", "5..", "0", "-0", "+0", "0.0", "-0.0", "00", "007", "1.", ".1", "+.1", "-.1", "1.0f", "1.0d",
      "1e400", "-1e400", "1e-400", "-1e-400", "1e39", "3.4028235e38", "3.4028236e38", "3.40282357e38", "3.4028235677973366e38", "3.40282356779733661637539395458142568448e38", "1.4e-45", "7e-46", "7.006492321624085e-46", "7.006492321624086e-46", "1e-46",
      "4.9e-324", "2.5e-324", "2.4703282292062327e-324", "2.4703282292062328e-324", "2.47032822920623272088284396434110686182e-324", "1.7976931348623157e308", "1.7976931348623158e308", "1.7976931348623159e308", "1.797693134862315807e308",
      "9007199254740993", "9007199254740992.5", "16777217", "16777216.5", "16777217.0000001", "0.1", "0.10000000149011612", "0.100000001490116119384765625", "1.00000017881393432617187500", "1.00000017881393432617187501", "1.000000178813934326171875", "1.0000001788139343261718749999",
      "123456789012345678901234567890", "0.000000000000000000000000000000000000000000001", "1e2147483648", "1e-2147483649", "1e99999999999999999999", "0e99999999999999999999", "0.0e-99999999999999999999",
      "1.5F ", " 1.5 f", "1.5ff", "0x", "0X1P1", "0x1P+1", "0x1p-1", "１", "٣", "1e٣", "+", "++1", "1+", "1-", "1e1e1", "1E", "1.0E", "1.0E+", "true", "null", "0b1", "1h", "1.0e1.0", "0x1.0", "0x1e5", "0x1e5p0", "1p5" };
    for (String s : fixed) ps.add(s);
    // many digits around rounding boundaries: toString output with extra digits appended
    for (int i=0; i<400; ++i)
    {
      float f = Float.intBitsToFloat(r.nextInt());
      if (Float.isNaN(f) || Float.isInfinite(f)) continue;
      String s = new java.math.BigDecimal(f).toString();
      ps.add(s);
      // exact midpoint between f and its successor
      java.math.BigDecimal mid = new java.math.BigDecimal(f).add(new java.math.BigDecimal(Math.nextUp(f))).divide(new java.math.BigDecimal(2));
      if (!Float.isInfinite(Math.nextUp(f))) { ps.add(mid.toString()); ps.add(mid.toString() + "1"); }
      ps.add(Float.toString(f));
      ps.add(Double.toString(r.nextDouble() * Math.pow(10, r.nextInt(80) - 40)));
    }
    for (int i=0; i<300; ++i)
    {
      double d = Double.longBitsToDouble(r.nextLong());
      if (Double.isNaN(d) || Double.isInfinite(d)) continue;
      ps.add(new java.math.BigDecimal(d).toString());
      java.math.BigDecimal mid = new java.math.BigDecimal(d).add(new java.math.BigDecimal(Math.nextUp(d))).divide(new java.math.BigDecimal(2));
      if (!Double.isInfinite(Math.nextUp(d))) { ps.add(mid.toString()); }
      ps.add(Double.toString(d));
      // random digit strings
      StringBuilder s = new StringBuilder();
      if (r.nextInt(4) == 0) s.append('-');
      int nd = 1 + r.nextInt(30);
      int dot = r.nextInt(nd + 1);
      for (int k=0; k<nd; ++k) { if (k == dot) s.append('.'); s.append((char)('0' + r.nextInt(10))); }
      if (r.nextBoolean()) s.append('e').append(r.nextInt(700) - 350);
      ps.add(s.toString());
      // random hex floats
      StringBuilder h = new StringBuilder("0x");
      int hn = 1 + r.nextInt(24);
      int hdot = r.nextInt(hn + 1);
      for (int k=0; k<hn; ++k) { if (k == hdot) h.append('.'); h.append("0123456789abcdefABCDEF".charAt(r.nextInt(22))); }
      h.append('p').append(r.nextInt(2400) - 1200);
      ps.add(h.toString());
    }
    for (String s : ps)
    {
      out.println("PF\t" + esc(s) + "\t" + pf(s));
      out.println("PD\t" + esc(s) + "\t" + pd(s));
    }
    out.close();
  }

////////////////////////////////////////////////////////////////
// Text
////////////////////////////////////////////////////////////////

  static final String ALPHA = "abcXYZ019 \t\n\r\\\"$'<>&=:.,;-_/#!\u0000\u0001\u001f\u007f é€　";

  static String rstr(Random r, int max)
  {
    int n = r.nextInt(max + 1);
    StringBuilder s = new StringBuilder();
    for (int i=0; i<n; ++i)
    {
      if (r.nextInt(40) == 0) s.append("😀");
      else s.append(ALPHA.charAt(r.nextInt(ALPHA.length())));
    }
    return s.toString();
  }

  static String rword(Random r, String alpha, int max)
  {
    int n = r.nextInt(max + 1);
    StringBuilder s = new StringBuilder();
    for (int i=0; i<n; ++i) s.append(alpha.charAt(r.nextInt(alpha.length())));
    return s.toString();
  }

  static void text(File outDir) throws Exception
  {
    final PrintWriter out = new PrintWriter(new OutputStreamWriter(new FileOutputStream(new File(outDir, "text_util.txt")), "UTF-8"));
    final Random r = new Random(4242L);

    for (int i=-300; i<=300; i += 3)
    {
      final int b = i;
      out.println("byteToString\t" + b + "\t" + res(() -> TextUtil.byteToString(b)));
      out.println("byteToHexString\t" + b + "\t" + res(() -> TextUtil.byteToHexString(b)));
      out.println("byteToChar\t" + b + "\t" + res(() -> "" + TextUtil.byteToChar(b, '.')));
    }
    for (int i=0; i<200; ++i)
    {
      final int v = i < 20 ? (1 << i) - 1 : r.nextInt() >> r.nextInt(32);
      final int min = r.nextInt(12) - 1;
      out.println("intToHexString\t" + v + "\t" + res(() -> TextUtil.intToHexString(v)));
      out.println("intToHexStringMin\t" + v + "\t" + min + "\t" + res(() -> TextUtil.intToHexString(v, min)));
      out.println("toHexStringJ\t" + v + "\t" + res(() -> Integer.toHexString(v)));
      final byte[] bytes = new byte[r.nextInt(20)];
      r.nextBytes(bytes);
      out.println("toHexString\t" + hex(bytes) + "\t" + res(() -> TextUtil.toHexString(bytes)));
      final int off = bytes.length == 0 ? 0 : r.nextInt(bytes.length);
      final int len = bytes.length == 0 ? 0 : r.nextInt(bytes.length - off + 1);
      out.println("arrayToHex\t" + hex(bytes) + "\t" + off + "\t" + len + "\t" + res(() -> ArrayUtil.toHex(bytes, off, len)));
      out.println("base64\t" + hex(bytes) + "\t" + res(() -> sedona.util.Base64.encode(bytes)));
      final int linelen = 1 + r.nextInt(12);
      out.println("base64Lines\t" + hex(bytes) + "\t" + linelen + "\t" + res(() -> sedona.util.Base64.encode(bytes, linelen)));
      final int[] ints = new int[r.nextInt(6)];
      for (int k=0; k<ints.length; ++k) ints[k] = r.nextInt(2001) - 1000;
      StringBuilder is = new StringBuilder();
      is.append(ints.length);
      for (int k=0; k<ints.length; ++k) is.append('\t').append(ints[k]);
      out.println("arrayToString\t" + is + "\t" + res(() -> ArrayUtil.toString(ints)));
    }
    for (int c=0; c<200; ++c)
    {
      final char ch = (char)c;
      out.println("charToInt\t" + esc("" + ch) + "\t" + res(() -> "" + TextUtil.charToInt(ch)));
      out.println("hexCharToInt\t" + esc("" + ch) + "\t" + res(() -> "" + TextUtil.hexCharToInt(ch)));
      out.println("toUpperCaseChar\t" + esc("" + ch) + "\t" + res(() -> "" + TextUtil.toUpperCase(ch)));
      out.println("toLowerCaseChar\t" + esc("" + ch) + "\t" + res(() -> "" + TextUtil.toLowerCase(ch)));
    }
    String b64 = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/+/==\n *";
    String[] b64fixed = { "", "Zg==", "Zm8=", "Zm9v", "Zg", "Zm9vYg", "Zm9*", "Zm9v\nYmFy", "****", "*Zm9vYmFy", "=", "==", "===", "====", "Z===", "Zg=x", "Zg==Zg==", "Z*g=", "Zm9v=", "Zm9vY", "éééé", "Zm9v YmFy ", "Zm 9v", " Zm9v" };
    for (final String s : b64fixed) out.println("base64Decode\t" + esc(s) + "\t" + res(() -> hex(sedona.util.Base64.decode(s))));
    for (int i=0; i<300; ++i)
    {
      final String s = rword(r, b64, 24);
      out.println("base64Decode\t" + esc(s) + "\t" + res(() -> hex(sedona.util.Base64.decode(s))));
    }
    for (int i=0; i<300; ++i)
    {
      final String s = i < 5 ? "" : rstr(r, 12);
      final String hx = rword(r, "0123456789abcdefABCDEFg ", 18);
      final int w = r.nextInt(30) - 3;
      out.println("isHex\t" + esc(hx) + "\t" + res(() -> "" + TextUtil.isHex(hx)));
      out.println("parseHexLong\t" + esc(hx) + "\t" + res(() -> "" + TextUtil.parseHexLong(hx)));
      out.println("toLiteral\t" + esc(s) + "\t" + res(() -> TextUtil.toLiteral(s)));
      out.println("fromLiteral\t" + esc(s) + "\t" + res(() -> TextUtil.fromLiteral(s)));
      final String lit = rword(r, "ab\\0nrt\"$q ", 10);
      out.println("fromLiteral\t" + esc(lit) + "\t" + res(() -> TextUtil.fromLiteral(lit)));
      out.println("getSpaces\t" + (w*5) + "\t" + res(() -> "" + TextUtil.getSpaces(w*5).length()));
      out.println("padRight\t" + esc(s) + "\t" + w + "\t" + res(() -> TextUtil.padRight(s, w)));
      out.println("pad\t" + esc(s) + "\t" + w + "\t" + res(() -> TextUtil.pad(s, w)));
      out.println("padLeft\t" + esc(s) + "\t" + w + "\t" + res(() -> TextUtil.padLeft(s, w)));
      final String bmp = s.replace("😀", "?");
      final int tw = r.nextInt(14);
      out.println("truncate\t" + esc(bmp) + "\t" + tw + "\t" + res(() -> TextUtil.truncate(bmp, tw)));
      out.println("toUpperCase\t" + esc(s) + "\t" + res(() -> TextUtil.toUpperCase(s)));
      out.println("toLowerCase\t" + esc(s) + "\t" + res(() -> TextUtil.toLowerCase(s)));
      if (s.length() > 0 && !Character.isSurrogate(s.charAt(0)))
      {
        out.println("capitalize\t" + esc(s) + "\t" + res(() -> TextUtil.capitalize(s)));
        out.println("decapitalize\t" + esc(s) + "\t" + res(() -> TextUtil.decapitalize(s)));
      }
      final String cn = rword(r, "abC.;[L$", 12);
      if (cn.length() > 0 && !cn.endsWith(".")) out.println("getClassName\t" + esc(cn) + "\t" + res(() -> TextUtil.getClassName(cn)));
      out.println("getPackageName\t" + esc(cn) + "\t" + res(() -> TextUtil.getPackageName(cn)));
      out.println("trimLeft\t" + esc(s) + "\t" + res(() -> TextUtil.trimLeft(s)));
      out.println("trimRight\t" + esc(s) + "\t" + res(() -> TextUtil.trimRight(s)));
      out.println("trim\t" + esc(s) + "\t" + res(() -> s.trim()));
      out.println("hashCode\t" + esc(s) + "\t" + res(() -> "" + s.hashCode()));
      out.println("length\t" + esc(s) + "\t" + res(() -> "" + s.length()));
      final String s2 = rstr(r, 12);
      out.println("compareTo\t" + esc(s) + "\t" + esc(s2) + "\t" + res(() -> "" + Integer.signum(s.compareTo(s2))));
      out.println("caseInsensitiveCompare\t" + esc(s) + "\t" + esc(s2) + "\t" + res(() -> "" + Integer.signum(TextUtil.caseInsensitiveComparator.compare(s, s2))));
      out.println("safe\t" + esc(s) + "\t" + res(() -> { StringWriter sw = new StringWriter(); XWriter.safe(sw, s, true); return sw.toString(); }));
      out.println("safeNoWs\t" + esc(s) + "\t" + res(() -> { StringWriter sw = new StringWriter(); XWriter.safe(sw, s, false); return sw.toString(); }));

      final String sp = rword(r, "ab, ,\t;c", 14);
      final char delim = ",; a".charAt(r.nextInt(4));
      out.println("split\t" + esc(sp) + "\t" + esc("" + delim) + "\t" + arrOrEx(() -> TextUtil.split(sp, delim)));
      out.println("splitAndTrim\t" + esc(sp) + "\t" + esc("" + delim) + "\t" + arrOrEx(() -> TextUtil.splitAndTrim(sp, delim)));
      final String[] parts = TextUtil.split(sp, ',');
      final String sep = rword(r, ", -", 3);
      out.println("join\t" + esc(sep) + "\t" + arr(parts) + "\t" + res(() -> TextUtil.join(parts, sep)));
      out.println("joinChar\t" + esc("" + delim) + "\t" + arr(parts) + "\t" + res(() -> TextUtil.join(parts, delim)));
      if (parts.length > 0)
      {
        final int a = r.nextInt(parts.length), b = a + r.nextInt(parts.length - a + 1);
        out.println("joinRange\t" + esc(sep) + "\t" + a + "\t" + b + "\t" + arr(parts) + "\t" + res(() -> TextUtil.join(parts, a, b, sep)));
      }

      final String text = rword(r, "abab ", 16);
      final String oldS = i % 25 == 0 ? "" : rword(r, "ab ", 3);
      final String newS = rword(r, "abxy", 4);
      final int from = r.nextInt(24) - 4;
      out.println("replace\t" + esc(text) + "\t" + esc(oldS) + "\t" + esc(newS) + "\t" + res(() -> TextUtil.replace(text, oldS, newS)));
      out.println("indexOf\t" + esc(text) + "\t" + esc(oldS) + "\t" + from + "\t" + res(() -> "" + TextUtil.indexOf(new StringBuffer(text), oldS, from)));

      final int kb = i < 40 ? i * 51 : (i < 60 ? -(i - 39) * 51 : r.nextInt() >> r.nextInt(31));
      out.println("kb\t" + kb + "\t" + res(() -> TextUtil.kb(kb)));
      out.println("getBase\t" + esc(cn) + "\t" + res(() -> FileUtil.getBase(cn)));
      out.println("getExtension\t" + esc(cn) + "\t" + res(() -> FileUtil.getExtension(cn)));

      final String vendor = rword(r, "abcXYZ019 -_", 40);
      out.println("checkVendorName\t" + esc(vendor) + "\t" + res(() -> { VendorUtil.checkVendorName(vendor); return "ok"; }));
      final String pid = rword(r, "abcXYZ-", 6);
      final String vshort = rword(r, "abXY", 2);
      out.println("checkPlatformPrefix\t" + esc(vshort) + "\t" + esc(pid) + "\t" + res(() -> { VendorUtil.checkPlatformPrefix(vshort, pid); return "ok"; }));
    }
    // more kb around rounding ties
    for (int k : new int[] { 0, 1, 51, 52, 102, 103, 153, 154, 512, 563, 564, 614, 615, 1023, 1024, 1025, 1075, 1076, 1126, 1127, 1128, 1536, 10240, 123456, 1048576, Integer.MAX_VALUE, Integer.MIN_VALUE, -1, -51, -52, -512, -1024, -1536 })
    {
      final int kb = k;
      out.println("kb\t" + kb + "\t" + res(() -> TextUtil.kb(kb)));
    }

    // Version
    String[] vers = { "", "0", "1", "1.0", "1.2.29", "01.002", "1..2", ".1.", ".", "..", "+1.2", "-1", "1.-2", " 1", "1 ", "1.2x", "a", "1.a", "99999999999", "2147483647", "2147483648",
      "1.1.1.1.1.1.1.1.1.1.1.1.1.1.1.1", "1.1.1.1.1.1.1.1.1.1.1.1.1.1.1.1.1", "1.2.3.4", "1.2.3.4.5", "0.0", "10", "2", "1.10", "1.9", "1.0.1" };
    for (final String a : vers)
    {
      out.println("version\t" + esc(a) + "\t" + res(() -> { Version v = new Version(a); return v.toString() + "|" + v.size() + "|" + v.major() + "|" + v.minor() + "|" + v.build() + "|" + v.patch() + "|" + v.isNull() + "|" + v.hashCode() + "|" + v.toString(2); }));
      for (final String b : vers)
      {
        Version va, vb;
        try { va = new Version(a); vb = new Version(b); } catch (Exception e) { continue; }
        final Version fa = va, fb = vb;
        out.println("versionCompare\t" + esc(a) + "\t" + esc(b) + "\t" + res(() -> fa.compareTo(fb) + "|" + fa.equals(fb)));
      }
    }

    // Abstime
    String[] times = { "", "2000", "2000-02-29", "2000-02-29T12:34:56", "2000-02-29T12:34:56.789", "2000/02/29T12:34:56Z", "2000-02-29 12:34:56Z", "2000-02-29T12:34:56.789X", "2000-02-29T12:34:56.Z", "2000-02-29T12:34:56+",
      "2000-02-29T12:34:56+01:0", "2000-02-29T12:34:56.789Z", "2000-02-29T08:34:56.789-04:00", "2000-02-29T18:04:56.789+05:30", "2000-02-29T12:34:56Z", "2000-02-29T12:34:56.7Z", "2000-02-29T12:34:56.78Z", "2000-02-29T12:34:56.789999Z",
      "2000-02-29T12:34:56.789-4", "2000-02-29T12:34:56.789-04", "2000-02-29T12:34:56.789Zjunk", "1970-01-01T00:00:00.000Z", "1999-13-01T00:00:00Z", "2000-03-00T00:00:00Z", "2000-01-01T24:00:00Z", "2000-00-00T00:00:00Z",
      "2000-02-30T25:61:61.999Z", "2009-06-25T13:45:02.123-04:00", "2026-12-01T09:18:11.000+03:00", "2000-02-29T12:34:56+0100", "2000-02-29T12:34:56+01:00:00", "2000-02-29T12:34:56+1:30", "2000-02-29T12:34:56+12:", "2000-02-29T12:34:56+:30",
      "2000-02-29T12:34:56.1234567+01:00", "2000-02-29T12:34:56.+01:00", "2000-02-29T12:34:56.12", "2000-02-29T12:34:56.1", "2000-02-29T12:34:56.", "2000-02-29T12:34:56z", "2000-02-29t12:34:56Z", "20a0-02-29T12:34:56Z", "2000-0b-29T12:34:56Z",
      "2000-02-29T12:34:5cZ", "2000-02-29T12:34:56.a00Z", "2000-02-29T12:34:56+a0:00", "2000-02-29T12:34:56-00:00", "2000-02-29T12:34:56+00:00", "1969-12-31T23:59:59.999Z", "1900-01-01T00:00:00Z", "1600-01-01T00:00:00Z", "1583-01-01T00:00:00Z",
      "2100-02-28T23:59:59.999Z", "2100-03-01T00:00:00Z", "2400-02-29T00:00:00Z", "9999-12-31T23:59:59.999Z", "2038-01-19T03:14:08Z", "2000-12-31T23:59:59.999+14:00", "2000-01-01T00:00:00.000-12:00", "2000-02-29T12:34:56+99:99" };
    for (final String t : times)
      out.println("abstimeParse\t" + esc(t) + "\t" + res(() -> "" + Abstime.parse(t).getMillis()));
    TimeZone utc = TimeZone.getTimeZone("UTC");
    SimpleDateFormat stamp = new SimpleDateFormat("dd-MMM-yyyy HH:mm");
    for (int i=0; i<400; ++i)
    {
      // from 1600 to 2400, plus a few hand picked
      final long millis = i == 0 ? 0 : i == 1 ? 1 : i == 2 ? 951827696789L : i == 3 ? -1 : (long)(r.nextDouble() * 25246080000000L) - 11676096000000L;
      final int offMin = i % 3 == 0 ? 0 : (r.nextInt(57) - 28) * 30;
      final TimeZone tz = offMin == 0 ? utc : new SimpleTimeZone(offMin * 60000, "Offset");
      out.println("abstime\t" + millis + "\t" + (offMin * 60000) + "\t" + res(() -> {
        Abstime a = Abstime.make(millis, tz);
        return a.encode() + "|" + a.getYear() + "|" + a.getMonth() + "|" + a.getDay() + "|" + a.getHour() + "|" + a.getMinute() + "|" + a.getSecond() + "|" + a.getMillisecond()
          + "|" + a.getWeekday() + "|" + a.getTimeOfDayMillis() + "|" + a.getTimeZoneOffset() + "|" + a.inDaylightTime() + "|" + a.isLeapDay() + "|" + a.hashCode();
      }));
      // default time zone is UTC (see usage): Abstime.toString and Env.timestamp formats
      out.println("abstimeToString\t" + millis + "\t" + res(() -> Abstime.make(millis).toString()));
      out.println("timestamp\t" + millis + "\t" + res(() -> stamp.format(new Date(millis))));
    }
    for (int y : new int[] { 1500, 1581, 1582, 1600, 1700, 1900, 1996, 2000, 2001, 2004, 2100, 2400 })
    {
      final int year = y;
      out.println("leapYear\t" + year + "\t" + res(() -> Abstime.isLeapYear(year) + "|" + Abstime.getDaysInYear(year)));
      for (int m=0; m<=13; ++m)
      {
        final int month = m;
        out.println("daysInMonth\t" + year + "\t" + month + "\t" + res(() -> "" + Abstime.getDaysInMonth(year, month)));
      }
    }

    // UserUtil, Upload digest
    for (int i=0; i<40; ++i)
    {
      final String u = rword(r, "abcXYZ019 é", 10), p = rword(r, "abcXYZ019 :€", 10);
      out.println("credentials\t" + esc(u) + "\t" + esc(p) + "\t" + res(() -> hex(UserUtil.credentials(u, p))));
      out.println("makeDigest\t" + esc(u) + "\t" + esc(p) + "\t" + res(() -> sedona.util.sedonadev.Upload.makeDigest(u, p)));
    }
    out.close();
  }

  interface ArrCall { String[] run() throws Exception; }
  static String arrOrEx(ArrCall c)
  {
    try { return "=" + arr(c.run()); }
    catch (Throwable e) { return "!" + esc(e.toString()); }
  }

////////////////////////////////////////////////////////////////
// Buf
////////////////////////////////////////////////////////////////

  static void buf(File outDir) throws Exception
  {
    PrintWriter out = new PrintWriter(new OutputStreamWriter(new FileOutputStream(new File(outDir, "buf.txt")), "UTF-8"));
    Random r = new Random(777L);
    for (int n=0; n<400; ++n)
    {
      Buf b = n % 5 == 0 ? new Buf(r.nextInt(8)) : new Buf();
      StringBuilder ops = new StringBuilder();
      if (r.nextInt(3) == 0) { b.bigEndian = false; ops.append("LE"); } else ops.append("BE");
      int nops = r.nextInt(14);
      for (int i=0; i<nops; ++i)
      {
        int pos = r.nextInt(b.size + 6);
        switch (r.nextInt(24))
        {
          case 0: { int v = r.nextInt(600) - 150; b.u1(v); ops.append(" u1:" + v); break; }
          case 1: { int v = r.nextInt(600) - 150; b.s1(v); ops.append(" s1:" + v); break; }
          case 2: { int v = r.nextInt(140000) - 70000; b.u2(v); ops.append(" u2:" + v); break; }
          case 3: { int v = r.nextInt(140000) - 70000; b.s2(v); ops.append(" s2:" + v); break; }
          case 4: { int v = r.nextInt(); b.i4(v); ops.append(" i4:" + v); break; }
          case 5: { long v = r.nextLong(); b.i8(v); ops.append(" i8:" + v); break; }
          case 6: { int v = r.nextInt(8) == 0 ? (0x7f800000 | r.nextInt()) : r.nextInt(); b.f4(Float.intBitsToFloat(v)); ops.append(" f4:" + String.format("%08x", v)); break; }
          case 7: { long v = r.nextInt(8) == 0 ? (0x7ff0000000000000L | r.nextLong()) : r.nextLong(); b.f8(Double.longBitsToDouble(v)); ops.append(" f8:" + String.format("%016x", v)); break; }
          case 8: { String s = rword(r, "abcXYZ019 _-", 8); b.str(s); ops.append(" str:" + hex(s.getBytes("UTF-8")) + "."); break; }
          case 9: { boolean v = r.nextBoolean(); b.bool(v); ops.append(" bool:" + (v ? 1 : 0)); break; }
          case 10: { int v = r.nextInt(600) - 150; b.u1(pos, v); ops.append(" u1@:" + pos + ":" + v); break; }
          case 11: { int v = r.nextInt(140000) - 70000; b.u2(pos, v); ops.append(" u2@:" + pos + ":" + v); break; }
          case 12: { int v = r.nextInt(); b.i4(pos, v); ops.append(" i4@:" + pos + ":" + v); break; }
          case 13: { long v = r.nextLong(); b.i8(pos, v); ops.append(" i8@:" + pos + ":" + v); break; }
          case 14: { int v = r.nextInt(7); b.pad(v); ops.append(" pad:" + v); break; }
          case 15: { int v = 1 + r.nextInt(8); b.align(v); ops.append(" align:" + v); break; }
          case 16: { b.seek(pos); ops.append(" seek:" + pos); break; }
          case 17: { b.truncate(pos); ops.append(" trunc:" + pos); break; }
          case 18: { byte[] w = new byte[r.nextInt(9)]; r.nextBytes(w); b.write(w); ops.append(" w:" + hex(w) + "."); break; }
          case 19: { byte[] w = new byte[r.nextInt(9)]; r.nextBytes(w); b.append(new Buf(w)); ops.append(" app:" + hex(w) + "."); break; }
          case 20: { int v = r.nextInt(8) == 0 ? (0x7f800000 | r.nextInt()) : r.nextInt(); b.f4(pos, Float.intBitsToFloat(v)); ops.append(" f4@:" + pos + ":" + String.format("%08x", v)); break; }
          case 21: { long v = r.nextLong(); b.f8(pos, Double.longBitsToDouble(v)); ops.append(" f8@:" + pos + ":" + String.format("%016x", v)); break; }
          case 22: { int v = r.nextInt(140000) - 70000; b.s2(pos, v); ops.append(" s2@:" + pos + ":" + v); break; }
          case 23: { if (r.nextInt(6) == 0) { b.clear(); ops.append(" clear"); } else { b.flip(); ops.append(" flip"); } break; }
        }
      }
      Buf enc = new Buf();
      b.encodeBinary(enc);
      out.println("B\t" + ops + "\t" + b.size() + "\t" + b.pos() + "\t" + hex(b.trim()) + "\t" + b.toString() + "\t" + b.hashCode() + "\t" + b.encodeString()
        + "\t" + esc(b.dumpToString()) + "\t" + hex(enc.trim()) + "\t" + b.available());

      // reads
      int start = b.size == 0 ? 0 : r.nextInt(b.size);
      b.seek(start);
      StringBuilder rd = new StringBuilder();
      rd.append(start);
      int nreads = 1 + r.nextInt(10);
      for (int i=0; i<nreads; ++i)
      {
        String op, val;
        int sel = r.nextInt(16);
        int k = sel == 12 ? r.nextInt(4) : r.nextInt(6);
        String[] names = { "u1", "s1", "u2", "s2", "i4", "i8", "f4", "f8", "bool", "read", "peek", "avail", "skip:" + k, "readn:" + k, "str", "get" };
        op = names[sel];
        try
        {
          switch (sel)
          {
            case 0: val = "" + b.u1(); break;
            case 1: val = "" + b.s1(); break;
            case 2: val = "" + b.u2(); break;
            case 3: val = "" + b.s2(); break;
            case 4: val = "" + b.i4(); break;
            case 5: val = "" + b.i8(); break;
            case 6: val = String.format("%08x", Float.floatToRawIntBits(b.f4())); break;
            case 7: val = String.format("%016x", Double.doubleToRawLongBits(b.f8())); break;
            case 8: val = "" + b.bool(); break;
            case 9: val = "" + b.read(); break;
            case 10: val = "" + b.peek(); break;
            case 11: val = "" + b.available(); break;
            case 12: val = "" + b.skipBytes(k); break;
            case 13: { byte[] buf = new byte[k]; int got = b.read(buf); val = got + ":" + (got > 0 ? hex(buf, got) : "") + "."; break; }
            case 14: val = esc(b.str()) + "."; break;
            default: val = b.size == 0 ? "none" : "" + b.get(b.size - 1); break;
          }
        }
        catch (EOFException e) { val = "EOF@" + b.pos(); }
        rd.append('\t').append(op).append('=').append(val);
      }
      rd.append("\tpos=" + b.pos());
      out.println("R\t" + rd);
    }

    // literals
    String[] lits = { "0x[]", "0x[00abff]", "0x[00 ab\n\tff]", "00abff", "0x[a]", "0x[zz]", "0x[ABCDEF0123456789]", "0x[0g]", "0x[ 1 2 ]", "0x[12", "0x12]", "0x[1\r2]", "0x[12 3]", "0X[12]", " 0x[12]", "0x[12] " };
    for (final String s : lits)
      out.println("L\t" + esc(s) + "\t" + res(() -> { Buf b = Buf.fromString(s); return b.toString() + "|" + b.size() + "|" + b.pos(); }));

    // binary decode
    String[] bins = { "", "00", "0000", "0003010203", "00030102", "000301020304", "ffff", "0001ff" };
    for (final String s : bins)
    {
      final byte[] raw = new byte[s.length() / 2];
      for (int i=0; i<raw.length; ++i) raw[i] = (byte)Integer.parseInt(s.substring(i*2, i*2+2), 16);
      out.println("DB\t" + s + "\t" + res(() -> { Buf in = new Buf(raw); Buf b = (Buf)new Buf().decodeBinary(in); return b.toString() + "|" + in.pos(); }));
    }
    // non ascii str
    for (final String s : new String[] { "", "abc", "aé", "\u0080", "\u007f", "ab€cd" })
      out.println("STR\t" + esc(s) + "\t" + res(() -> { Buf b = new Buf(); b.str(s); return b.toString(); }));
    out.close();
  }

////////////////////////////////////////////////////////////////
// Properties
////////////////////////////////////////////////////////////////

  static void props(File root, File outDir) throws Exception
  {
    PrintWriter out = new PrintWriter(new OutputStreamWriter(new FileOutputStream(new File(outDir, "properties.txt")), "UTF-8"));
    Random r = new Random(99L);
    List<byte[]> inputs = new ArrayList<byte[]>();
    inputs.add(java.nio.file.Files.readAllBytes(new File(root, "lib/sedona.properties").toPath()));
    String[] fixed = { "", "a=b", "a=b\n", "a = b  \r\nc:d\re f\n", "# comment\n! other\n\n   \n  a=1\n", "key", "key=", "key   value with spaces", "key = = x", "key : :x", "a=1\na=2\n", "=v", ":v", " = v",
      "a\\=b=c\\td\\u0041\\q\\\\", "a\\ b = c", "a = one \\\n     two\\\n\tthree\nb=2", "a = x\\\\\nb = y", "a = x\\\n#not a comment", "a = x\\", "a = x\\\n\nb=1", "a=\\u00zz", "a=\\u12", "a=\\u0041\\u00e9\\u20AC",
      "\\\na=b", "\\\n\\\n", "a\\\n=b", "a=b\\\r\nc", "a=b\\\rc", "#c\\\na=b", "a\tb\tc", "a\fb", "\fa=b", "a=b\f", "a\\:b:c", "a\\#b=#c", "!a=b", "a!=b", "a#=b", " \t\f# c\nx=y", "a=\u00e9", "\u00e9=a",
      "a=b\n\n\n", "\n\n\na=b", "a=\\\n   \\\n   b", "a=  \\\n", "a  \\\n  =b", "a\\", "\\", "\\\\", "a=\\n\\r\\t\\f\\0\\b", "a b c d", "a:b=c", "a=b:c", "a\\tb=c", "sedonadev.org=http://sedonadev.org, http://localhost" };
    for (String f : fixed) inputs.add(f.getBytes("ISO-8859-1"));
    String alpha = "ab =:\\\\\t#!\n\n\r\fu0041xyz ";
    for (int i=0; i<300; ++i) inputs.add(rword(r, alpha, 40).getBytes("ISO-8859-1"));
    for (byte[] in : inputs)
    {
      String result;
      try
      {
        Properties p = new Properties();
        p.load(new ByteArrayInputStream(in));
        TreeMap<String,String> sorted = new TreeMap<String,String>();
        for (Object k : p.keySet()) sorted.put((String)k, p.getProperty((String)k));
        StringBuilder b = new StringBuilder("=" + sorted.size());
        for (Map.Entry<String,String> e : sorted.entrySet()) b.append('\t').append(esc(e.getKey())).append('\t').append(esc(e.getValue()));
        result = b.toString();
      }
      catch (Throwable e) { result = "!" + esc(e.toString()); }
      out.println("P\t" + hex(in) + "\t" + result);
    }
    out.close();
  }

  public static void main(String[] args) throws Exception
  {
    File root = new File(args[0]);
    File outDir = new File(args[1]);
    outDir.mkdirs();
    xmlFiles(root, outDir, new File(args[2]));
    xmlCasesOut(outDir);
    floats(outDir);
    text(outDir);
    buf(outDir);
    props(root, outDir);
    System.out.println("done; java.version=" + System.getProperty("java.version") + " tz=" + TimeZone.getDefault().getID());
  }
}
