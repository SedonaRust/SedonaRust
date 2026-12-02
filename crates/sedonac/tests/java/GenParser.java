//
// Differential data generator for the sedonac front end (Tokenizer, Parser, AST toString /
// AstWriter).  Runs the original classes from reference/sedona/lib/sedonac.jar and writes
// the expected outputs that crates/sedonac/tests/parser_differential.rs compares against.
//
// Usage (from the repository root, Java 21):
//
//   find src/kits -name '*.sedona' | sort > /tmp/sedonafiles.txt
//   javac -cp reference/sedona/lib/sedonac.jar:reference/sedona/lib/sedona.jar \
//         -d /tmp/genparser crates/sedonac/tests/java/GenParser.java
//   java -Dsedona.home=. -cp reference/sedona/lib/sedonac.jar:reference/sedona/lib/sedona.jar:/tmp/genparser \
//        GenParser . crates/sedonac/tests/data/parser /tmp/sedonafiles.txt [fullDumpDir]
//
// (sedona.home is only read: Env loads lib/sedona.properties.)
//
// Outputs (in <outDir>):
//   ast.sha1           for every source file, once with doc comments off and once with them
//                      on: the SHA-1 of the dump (tokens, AST dump, AstWriter output).  The
//                      full dumps are ~70 MB, so only digests are checked in; pass
//                      fullDumpDir to also write them (one file per kit) for diffing.
//   malformed.out      the full dump of every case of malformed.txt (read from <outDir>)
//
// The format is defined by this file; the Rust test produces the same text.
//

import java.io.*;
import java.util.*;
import sedona.Buf;
import sedona.xml.*;
import sedonac.*;
import sedonac.Compiler;
import sedonac.ast.*;
import sedonac.namespace.*;
import sedonac.parser.*;

public class GenParser
{
  public static void main(String[] args) throws Exception
  {
    File root = new File(args[0]);
    File outDir = new File(args[1]);
    List<String> files = new ArrayList<String>();
    BufferedReader r = new BufferedReader(new FileReader(args[2]));
    for (String line; (line = r.readLine()) != null; )
      if (line.trim().length() > 0) files.add(line.trim());
    r.close();

    // group the files by kit
    TreeMap<String, List<String>> byKit = new TreeMap<String, List<String>>();
    Map<String, String> kitNames = new HashMap<String, String>();
    for (String f : files)
    {
      String kitDir = kitDir(root, f);
      String kitName = kitNames.get(kitDir);
      if (kitName == null)
      {
        XElem xml = XParser.make(new File(root, kitDir + "/kit.xml")).parse();
        kitName = xml.get("name");
        kitNames.put(kitDir, kitName);
      }
      String key = kitDir.replace('/', '_');
      List<String> list = byKit.get(key);
      if (list == null) byKit.put(key, list = new ArrayList<String>());
      list.add(kitName + " " + f);
    }

    File fullDir = args.length > 3 ? new File(args[3]) : null;
    if (fullDir != null) fullDir.mkdirs();
    StringBuilder digests = new StringBuilder();
    for (Map.Entry<String, List<String>> e : byKit.entrySet())
    {
      StringBuilder full = new StringBuilder();
      for (String entry : e.getValue())
      {
        int sp = entry.indexOf(' ');
        String kit = entry.substring(0, sp);
        String f = entry.substring(sp+1);
        byte[] bytes = readAll(new File(root, f));
        for (int doc = 0; doc < 2; ++doc)
        {
          StringBuilder sb = new StringBuilder();
          sb.append("== file ").append(f).append(" kit ").append(kit).append(" doc ").append(doc == 1).append('\n');
          dumpSource(sb, kit, f, new String(bytes, "UTF-8"), doc == 1);
          digests.append(f).append(' ').append(kit).append(' ').append(doc == 1).append(' ').append(sha1(sb.toString())).append('\n');
          if (fullDir != null) full.append(sb);
        }
      }
      if (fullDir != null) write(new File(fullDir, e.getKey() + ".txt"), full.toString());
    }
    write(new File(outDir, "ast.sha1"), digests.toString());

    // malformed cases: separated by lines "===== <name> [doc]"
    String text = new String(readAll(new File(outDir, "malformed.txt")), "UTF-8");
    StringBuilder sb = new StringBuilder();
    String[] lines = text.split("\n", -1);
    String name = null; boolean doc = false; StringBuilder src = null;
    for (int i=0; i<=lines.length; ++i)
    {
      String line = i < lines.length ? lines[i] : "===== END";
      if (line.startsWith("===== "))
      {
        if (name != null)
        {
          String s = src.toString();
          if (s.endsWith("\n")) s = s.substring(0, s.length()-1);
          sb.append("== case ").append(name).append(" doc ").append(doc).append('\n');
          dumpSource(sb, "test", "test", s, doc);
        }
        String[] parts = line.substring(6).trim().split(" ");
        name = parts[0];
        doc = parts.length > 1 && parts[1].equals("doc");
        src = new StringBuilder();
      }
      else if (src != null)
      {
        src.append(line).append('\n');
      }
    }
    write(new File(outDir, "malformed.out"), sb.toString());
  }

  static String kitDir(File root, String f)
  {
    File dir = new File(root, f).getParentFile();
    while (!new File(dir, "kit.xml").exists()) dir = dir.getParentFile();
    String rootPath = root.getAbsoluteFile().toURI().normalize().getPath();
    String dirPath = dir.getAbsoluteFile().toURI().normalize().getPath();
    String rel = dirPath.substring(rootPath.length());
    if (rel.endsWith("/")) rel = rel.substring(0, rel.length()-1);
    return rel;
  }

  static String sha1(String s) throws Exception
  {
    byte[] d = java.security.MessageDigest.getInstance("SHA-1").digest(s.getBytes("UTF-8"));
    StringBuilder b = new StringBuilder();
    for (int i=0; i<d.length; ++i) b.append(String.format("%02x", d[i] & 0xff));
    return b.toString();
  }

  static byte[] readAll(File f) throws IOException
  {
    InputStream in = new FileInputStream(f);
    ByteArrayOutputStream out = new ByteArrayOutputStream();
    byte[] buf = new byte[8192];
    for (int n; (n = in.read(buf)) > 0; ) out.write(buf, 0, n);
    in.close();
    return out.toByteArray();
  }

  static void write(File f, String s) throws IOException
  {
    OutputStream out = new FileOutputStream(f);
    out.write(s.getBytes("UTF-8"));
    out.close();
  }

////////////////////////////////////////////////////////////////
// One source
////////////////////////////////////////////////////////////////

  static Compiler newCompiler(String kit, boolean doc)
  {
    Compiler c = new Compiler();
    c.doc = doc;
    c.ast = new KitDef(new Location("kit.xml"));
    c.ast.name = kit;
    return c;
  }

  static void dumpSource(StringBuilder sb, String kit, String filename, String source, boolean doc)
  {
    // tokens
    Compiler c = newCompiler(kit, doc);
    try
    {
      Token[] toks = new Tokenizer(c, filename, source.toCharArray()).tokenize();
      for (int i=0; i<toks.length; ++i)
        sb.append("tok ").append(tok(toks[i])).append('\n');
      sb.append("tokens ok\n");
    }
    catch (Exception e)
    {
      sb.append("tokens thrown ").append(thrown(e)).append('\n');
    }
    errors(sb, c);

    // parse
    c = newCompiler(kit, doc);
    TypeDef[] types = null;
    try
    {
      Parser p = new Parser(c, new Location(filename), new ByteArrayInputStream(source.getBytes("UTF-8")));
      types = p.parse();
      sb.append("parse ok\n");
    }
    catch (Exception e)
    {
      sb.append("parse thrown ").append(thrown(e)).append('\n');
    }
    errors(sb, c);
    if (types == null) return;

    for (int i=0; i<types.length; ++i)
      dumpType(sb, types[i]);

    // AstWriter
    for (int i=0; i<types.length; ++i)
    {
      StringWriter sw = new StringWriter();
      AstWriter out = new AstWriter(sw);
      String ex = null;
      try { types[i].write(out); }
      catch (Exception e) { ex = e.getClass().getName(); }
      out.flush();
      String text = sw.toString().replaceAll("(sedonac\\.ast\\.Stmt\\$[A-Za-z]+)@[0-9a-f]+", "$1@?");
      String[] lines = text.split("\n", -1);
      for (int j=0; j<lines.length; ++j)
        if (j < lines.length-1 || lines[j].length() > 0)
          sb.append("w ").append(esc(lines[j])).append('\n');
      if (ex != null) sb.append("w! ").append(ex).append('\n');
    }
  }

  static String thrown(Exception e)
  {
    if (e instanceof CompilerException)
    {
      CompilerException ce = (CompilerException)e;
      return "CompilerException " + loc(ce.location) + " " + esc(ce.getMessage());
    }
    return e.getClass().getName();
  }

  static void errors(StringBuilder sb, Compiler c)
  {
    CompilerException[] errs = c.errors();
    for (int i=0; i<errs.length; ++i)
      sb.append("err ").append(loc(errs[i].location)).append(' ').append(esc(errs[i].getMessage())).append('\n');
  }

////////////////////////////////////////////////////////////////
// AST dump
////////////////////////////////////////////////////////////////

  static void dumpType(StringBuilder sb, TypeDef t)
  {
    sb.append("type ").append(loc(t.loc)).append(" flags=").append(Integer.toHexString(t.flags))
      .append(" name=").append(t.name).append(" qname=").append(t.qname)
      .append(" base=").append(type(t.base)).append(" id=").append(t.id)
      .append(" doc=").append(str(t.doc)).append('\n');
    facets(sb, 1, t.facetDefs);
    Slot[] slots = t.slots();
    for (int i=0; i<slots.length; ++i)
    {
      SlotDef s = (SlotDef)slots[i];
      sb.append("  ").append(s instanceof FieldDef ? "field " : "method ").append(loc(s.loc))
        .append(" flags=").append(Integer.toHexString(s.flags)).append(" name=").append(s.name)
        .append(" qname=").append(s.qname).append(" doc=").append(str(s.doc)).append('\n');
      facets(sb, 2, s.facetDefs);
      String str;
      try { str = esc(s.toString()); } catch (Exception e) { str = "!" + e.getClass().getName(); }
      sb.append("    toString ").append(str).append('\n');
      if (s instanceof FieldDef)
      {
        FieldDef f = (FieldDef)s;
        sb.append("    type=").append(type(f.type)).append(" ctorLengthParam=").append(f.ctorLengthParam).append('\n');
        sb.append("    init\n");
        expr(sb, 3, f.init);
        if (f.ctorArgs == null) sb.append("    ctorArgs null\n");
        else
        {
          sb.append("    ctorArgs ").append(f.ctorArgs.length).append('\n');
          for (int j=0; j<f.ctorArgs.length; ++j) expr(sb, 3, f.ctorArgs[j]);
        }
      }
      else
      {
        MethodDef m = (MethodDef)s;
        sb.append("    ret=").append(type(m.ret)).append('\n');
        for (int j=0; j<m.params.length; ++j)
        {
          ParamDef p = m.params[j];
          sb.append("    param ").append(loc(p.loc)).append(" index=").append(p.index)
            .append(" type=").append(type(p.type)).append(" name=").append(p.name).append('\n');
        }
        block(sb, 2, m.code);
      }
    }
  }

  static void facets(StringBuilder sb, int indent, FacetDef[] facets)
  {
    for (int i=0; i<facets.length; ++i)
    {
      ind(sb, indent).append("facet ").append(loc(facets[i].loc)).append(" ").append(facets[i].name).append('\n');
      expr(sb, indent+1, facets[i].val);
    }
  }

  static void block(StringBuilder sb, int indent, Block b)
  {
    if (b == null) { ind(sb, indent).append("block null\n"); return; }
    ind(sb, indent).append("block ").append(loc(b.loc)).append(" n=").append(b.stmts.size())
      .append(" maxStack=").append(maxStack(b)).append('\n');
    for (int i=0; i<b.stmts.size(); ++i)
      stmt(sb, indent+1, (Stmt)b.stmts.get(i));
  }

  static String maxStack(Block b)
  {
    try { return "" + b.maxStack(); } catch (Exception e) { return "!" + e.getClass().getName(); }
  }

  static void stmt(StringBuilder sb, int indent, Stmt s)
  {
    if (s == null) { ind(sb, indent).append("stmt null\n"); return; }
    ind(sb, indent).append("stmt ").append(s.id).append(' ').append(simpleName(s)).append(' ')
      .append(loc(s.loc)).append(" label=").append(str(s.label)).append('\n');
    int i = indent + 1;
    switch (s.id)
    {
      case Stmt.EXPR_STMT: expr(sb, i, ((Stmt.ExprStmt)s).expr); break;
      case Stmt.LOCAL_DEF:
        Stmt.LocalDef l = (Stmt.LocalDef)s;
        ind(sb, i).append("local type=").append(type(l.type)).append(" name=").append(l.name).append('\n');
        expr(sb, i, l.init);
        break;
      case Stmt.RETURN: expr(sb, i, ((Stmt.Return)s).expr); break;
      case Stmt.IF:
        Stmt.If f = (Stmt.If)s;
        expr(sb, i, f.cond); block(sb, i, f.trueBlock); block(sb, i, f.falseBlock);
        break;
      case Stmt.FOR:
        Stmt.For fr = (Stmt.For)s;
        stmt(sb, i, fr.init); expr(sb, i, fr.cond); expr(sb, i, fr.update); block(sb, i, fr.block);
        break;
      case Stmt.FOREACH:
        Stmt.Foreach fe = (Stmt.Foreach)s;
        stmt(sb, i, fe.local); expr(sb, i, fe.array); expr(sb, i, fe.length); block(sb, i, fe.block);
        break;
      case Stmt.WHILE:
        Stmt.While w = (Stmt.While)s;
        expr(sb, i, w.cond); block(sb, i, w.block);
        break;
      case Stmt.DO_WHILE:
        Stmt.DoWhile d = (Stmt.DoWhile)s;
        expr(sb, i, d.cond); block(sb, i, d.block);
        break;
      case Stmt.ASSERT: expr(sb, i, ((Stmt.Assert)s).cond); break;
      case Stmt.GOTO: ind(sb, i).append("dest=").append(((Stmt.Goto)s).destLabel).append('\n'); break;
      case Stmt.SWITCH:
        Stmt.Switch sw = (Stmt.Switch)s;
        expr(sb, i, sw.cond);
        for (int j=0; j<sw.cases.length; ++j)
        {
          ind(sb, i).append("case ").append(loc(sw.cases[j].loc)).append('\n');
          expr(sb, i+1, sw.cases[j].label);
          block(sb, i+1, sw.cases[j].block);
        }
        ind(sb, i).append("default\n");
        block(sb, i+1, sw.defaultBlock);
        break;
    }
  }

  static void expr(StringBuilder sb, int indent, Expr e)
  {
    if (e == null) { ind(sb, indent).append("expr null\n"); return; }
    String str;
    try { str = esc(e.toString()); } catch (Exception ex) { str = "!" + ex.getClass().getName(); }
    String ms;
    try { ms = "" + e.maxStack(); } catch (Exception ex) { ms = "!" + ex.getClass().getName(); }
    ind(sb, indent).append("expr ").append(e.id).append(' ').append(simpleName(e)).append(' ')
      .append(loc(e.loc)).append(" type=").append(type(e.type)).append(" leave=").append(e.leave)
      .append(" maxStack=").append(ms).append(" str=").append(str).append('\n');
    int i = indent + 1;
    if (e instanceof Expr.Literal)
    {
      ind(sb, i).append("value ").append(value(((Expr.Literal)e).value)).append('\n');
    }
    else if (e instanceof Expr.Unary)
    {
      Expr.Unary u = (Expr.Unary)e;
      ind(sb, i).append("op ").append(tok(u.op)).append('\n');
      expr(sb, i, u.operand);
    }
    else if (e instanceof Expr.Binary)
    {
      Expr.Binary b = (Expr.Binary)e;
      ind(sb, i).append("op ").append(tok(b.op)).append('\n');
      expr(sb, i, b.lhs); expr(sb, i, b.rhs);
    }
    else if (e instanceof Expr.Cond)
    {
      Expr.Cond c = (Expr.Cond)e;
      ind(sb, i).append("op ").append(tok(c.op)).append('\n');
      for (int j=0; j<c.operands.size(); ++j) expr(sb, i, (Expr)c.operands.get(j));
    }
    else if (e instanceof Expr.Ternary)
    {
      Expr.Ternary t = (Expr.Ternary)e;
      expr(sb, i, t.cond); expr(sb, i, t.trueExpr); expr(sb, i, t.falseExpr);
    }
    else if (e instanceof Expr.Name)
    {
      Expr.Name n = (Expr.Name)e;
      ind(sb, i).append("name ").append(esc(n.name)).append(" safeNav=").append(n.safeNav).append('\n');
      expr(sb, i, n.target);
      if (e instanceof Expr.Call)
      {
        Expr.Call c = (Expr.Call)e;
        ind(sb, i).append("args ").append(c.args.length).append('\n');
        for (int j=0; j<c.args.length; ++j) expr(sb, i, c.args[j]);
      }
    }
    else if (e instanceof Expr.Index)
    {
      Expr.Index x = (Expr.Index)e;
      expr(sb, i, x.target); expr(sb, i, x.index);
    }
    else if (e instanceof Expr.Cast)
    {
      expr(sb, i, ((Expr.Cast)e).target);
    }
    else if (e instanceof Expr.New)
    {
      Expr.New n = (Expr.New)e;
      ind(sb, i).append("of ").append(type(n.of)).append('\n');
      expr(sb, i, n.arrayLength);
    }
    else if (e instanceof Expr.Delete)
    {
      expr(sb, i, ((Expr.Delete)e).target);
    }
  }

////////////////////////////////////////////////////////////////
// Values
////////////////////////////////////////////////////////////////

  static String value(Object v)
  {
    if (v == null) return "null";
    if (v instanceof Boolean) return "Z" + v;
    if (v instanceof Integer) return "I" + v;
    if (v instanceof Long) return "J" + v;
    if (v instanceof Float) return "F" + Integer.toHexString(Float.floatToIntBits((Float)v)) + "/" + v;
    if (v instanceof Double) return "D" + Long.toHexString(Double.doubleToLongBits((Double)v)) + "/" + v;
    if (v instanceof String) return "S" + esc((String)v);
    if (v instanceof Buf) return "B" + v;
    if (v instanceof Type) return "T" + type((Type)v);
    if (v instanceof Object[])
    {
      Object[] a = (Object[])v;
      StringBuilder s = new StringBuilder("[");
      for (int i=0; i<a.length; ++i) { if (i > 0) s.append(','); s.append(value(a[i])); }
      return s.append(']').toString();
    }
    return "?" + v.getClass().getName();
  }

  static String type(Type t)
  {
    if (t == null) return "null";
    if (t instanceof PrimitiveType) return "P:" + t.toString();
    if (t instanceof UnresolvedType)
    {
      UnresolvedType u = (UnresolvedType)t;
      return "U:" + u.name + "@" + loc(u.loc);
    }
    if (t instanceof ArrayType)
    {
      ArrayType a = (ArrayType)t;
      String len;
      if (a.len == null) len = "null";
      else if (a.len instanceof ArrayType.LiteralLen) len = "L" + a.len;
      else if (a.len instanceof ArrayType.UnresolvedLen) len = "U" + a.len;
      else len = "?" + a.len.getClass().getName();
      return "A[" + type(a.of) + ";" + len + ";" + a.isConst + "@" + loc(a.loc) + "]";
    }
    return "?" + t.getClass().getName() + ":" + t;
  }

  static String tok(Token t)
  {
    String s;
    try { s = esc(t.toString()); } catch (Exception e) { s = "!" + e.getClass().getName(); }
    String v = t.value == null ? "null" : value(t.value);
    return t.type + " " + loc(t.loc) + " " + v + " " + s;
  }

  static String loc(Location loc)
  {
    if (loc == null) return "null";
    return (loc.file == null ? "null" : loc.file) + ":" + loc.line + ":" + loc.col;
  }

  static String str(String s)
  {
    return s == null ? "null" : "\"" + esc(s) + "\"";
  }

  static StringBuilder ind(StringBuilder sb, int indent)
  {
    for (int i=0; i<indent; ++i) sb.append("  ");
    return sb;
  }

  static String simpleName(Object o)
  {
    String n = o.getClass().getName();
    return n.substring(n.lastIndexOf('.')+1);
  }

  static String esc(String s)
  {
    StringBuilder b = new StringBuilder();
    for (int i=0; i<s.length(); ++i)
    {
      char c = s.charAt(i);
      if (c == '\\') b.append("\\\\");
      else if (c == '\n') b.append("\\n");
      else if (c == '\t') b.append("\\t");
      else if (c == '\r') b.append("\\r");
      else if (c >= 0x20 && c <= 0x7e) b.append(c);
      else b.append(String.format("\\u%04x", (int)c));
    }
    return b.toString();
  }
}
