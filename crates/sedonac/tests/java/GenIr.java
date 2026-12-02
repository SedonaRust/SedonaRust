//
// Differential data generator for the IR reader/writer (track (b), see DESIGN.md).
//
// Usage (from the repo root, Java 21):
//
//   javac -cp reference/sedona/lib/sedonac.jar:reference/sedona/lib/sedona.jar \
//         -d "$TMPDIR/genir" crates/sedonac/tests/java/GenIr.java
//   java -Dsedona.home=reference/sedona -Duser.language=en -Duser.country=US \
//        -cp reference/sedona/lib/sedonac.jar:reference/sedona/lib/sedona.jar:"$TMPDIR/genir" \
//        GenIr testdata/golden/kits crates/sedonac/tests/data/ir
//
// Reads only the golden kits and tests/data/ir/errors/*.ir; writes into tests/data/ir:
//
//   <kit>.dump      the model IrReader builds for every .ir entry of the kit (in zip order)
//   roundtrip.txt   per entry: IrReader -> OrderIrTypes -> ResolveIR -> IrWriter equals the
//                   entry bytes ("OK") or not ("DIFF", followed by the differing lines)
//   errors.txt      per errors/*.ir file: the model dump or the exception and the errors
//                   recorded by the compiler
//

import java.io.*;
import java.util.*;
import java.util.zip.*;
import sedona.Facets;
import sedona.Value;
import sedonac.Compiler;
import sedonac.CompilerException;
import sedonac.Location;
import sedonac.ast.Expr;
import sedonac.ir.*;
import sedonac.namespace.*;
import sedonac.scode.SCode;
import sedonac.steps.OrderIrTypes;
import sedonac.steps.ResolveIR;

public class GenIr
{
  public static void main(String[] args) throws Exception
  {
    File kitsDir = new File(args[0]);
    File outDir = new File(args[1]);
    outDir.mkdirs();

    File[] files = kitsDir.listFiles();
    Arrays.sort(files);

    Compiler c = new Compiler();
    ArrayList kits = new ArrayList();
    ArrayList entries = new ArrayList();   // String[]{kit, entry} parallel to bytes
    ArrayList bytes = new ArrayList();
    HashMap entryTypes = new HashMap();    // kit|entry -> IrType

    for (int i=0; i<files.length; ++i)
    {
      File f = files[i];
      if (!f.getName().endsWith(".kit")) continue;
      String kitName = f.getName().substring(0, f.getName().indexOf('-'));
      IrKit kit = new IrKit(new Location(f), kitName);

      StringBuilder dump = new StringBuilder();
      ArrayList types = new ArrayList();
      HashMap map = new HashMap();
      ZipFile zip = new ZipFile(f);
      Enumeration it = zip.entries();
      while (it.hasMoreElements())
      {
        ZipEntry entry = (ZipEntry)it.nextElement();
        String name = entry.getName();
        if (!name.endsWith(".ir")) continue;
        byte[] data = readAll(zip.getInputStream(entry));
        IrType t = new IrReader(c, new Location(f.getName() + "|" + name), new ByteArrayInputStream(data)).readType(kit);
        types.add(t);
        map.put(t.name, t);
        entries.add(new String[] { kitName, name });
        bytes.add(data);
        entryTypes.put(kitName + "|" + name, t);
        dump.append("entry ").append(name).append("\n");
        dumpType(dump, t);
      }
      zip.close();
      kit.types = (IrType[])types.toArray(new IrType[types.size()]);
      kit.typesByName = map;
      c.ns.mount(kit);
      kits.add(kit);
      write(new File(outDir, kitName + ".dump"), dump.toString());
    }

    // resolve exactly like the image compile pipeline, then write back
    c.kits = (IrKit[])kits.toArray(new IrKit[kits.size()]);
    new OrderIrTypes(c).run();
    new ResolveIR(c).run();
    StringBuilder rt = new StringBuilder();
    int diffs = 0;
    for (int i=0; i<entries.size(); ++i)
    {
      String[] e = (String[])entries.get(i);
      IrType t = (IrType)entryTypes.get(e[0] + "|" + e[1]);
      ByteArrayOutputStream bout = new ByteArrayOutputStream();
      IrWriter out = new IrWriter(bout);
      out.writeType(t);
      out.flush();
      boolean ok = Arrays.equals(bout.toByteArray(), (byte[])bytes.get(i));
      if (!ok)
      {
        diffs++;
        String dd = System.getProperty("genir.diffdir");
        if (dd != null)
        {
          File df = new File(dd, e[0] + "/" + e[1]);
          df.getParentFile().mkdirs();
          FileOutputStream fo = new FileOutputStream(df);
          fo.write(bout.toByteArray());
          fo.close();
        }
      }
      rt.append(e[0]).append(' ').append(e[1]).append(' ').append(ok ? "OK" : "DIFF").append("\n");
      if (!ok) lineDiff(rt, new String((byte[])bytes.get(i), "UTF-8"), new String(bout.toByteArray(), "UTF-8"));
    }
    write(new File(outDir, "roundtrip.txt"), rt.toString());
    System.out.println("roundtrip: " + entries.size() + " entries, " + diffs + " diffs");

    // malformed (and one well-formed) inputs
    File[] errs = new File(outDir, "errors").listFiles();
    Arrays.sort(errs);
    StringBuilder es = new StringBuilder();
    for (int i=0; i<errs.length; ++i)
    {
      File f = errs[i];
      if (!f.getName().endsWith(".ir")) continue;
      es.append("== ").append(f.getName()).append("\n");
      Compiler ec = new Compiler();
      IrKit kit = new IrKit(null, "foo");
      try
      {
        byte[] data = readAll(new FileInputStream(f));
        IrType t = new IrReader(ec, new Location(f.getName()), new ByteArrayInputStream(data)).readType(kit);
        dumpType(es, t);
      }
      catch (CompilerException e)
      {
        es.append("thrown: ").append(e.toLogString()).append("\n");
      }
      catch (Exception e)
      {
        es.append("exception: ").append(e.getClass().getName()).append(": ").append(e.getMessage()).append("\n");
      }
      CompilerException[] recorded = ec.errors();
      for (int j=0; j<recorded.length; ++j)
        es.append("error: ").append(recorded[j].toLogString()).append("\n");
    }
    write(new File(outDir, "errors.txt"), es.toString());
  }

  /** The lines that differ (same line count expected; else just the counts). */
  static void lineDiff(StringBuilder s, String golden, String written)
  {
    String[] a = golden.split("\n", -1);
    String[] b = written.split("\n", -1);
    if (a.length != b.length)
    {
      s.append("  lines golden=").append(a.length).append(" written=").append(b.length).append("\n");
      return;
    }
    for (int i=0; i<a.length; ++i)
    {
      if (a[i].equals(b[i])) continue;
      s.append("  ").append(i+1).append(" - ").append(a[i]).append("\n");
      s.append("  ").append(i+1).append(" + ").append(b[i]).append("\n");
    }
  }

//////////////////////////////////////////////////////////////////////////
// Dump
//////////////////////////////////////////////////////////////////////////

  static void dumpType(StringBuilder s, IrType t)
  {
    s.append("type ").append(t.qname).append(" name=").append(t.name)
     .append(" flags=").append(t.flags).append(" id=").append(t.id)
     .append(" base=").append(t.base).append("\n");
    dumpFacets(s, "  ", t.facets);
    s.append("  slots=").append(t.slots.size()).append(" byName=").append(t.slotsByName.size()).append("\n");
    for (int i=0; i<t.declared.length; ++i)
    {
      IrSlot slot = t.declared[i];
      if (t.slots.get(i) != slot) s.append("  !slots[").append(i).append("] differs\n");
      dumpSlot(s, slot);
    }
  }

  static void dumpSlot(StringBuilder s, IrSlot slot)
  {
    s.append("  ").append(slot instanceof IrMethod ? "method " : "field ").append(slot.qname)
     .append(" name=").append(slot.name)
     .append(" flags=").append(slot.flags).append(" rtFlags=").append(slot.rtFlags)
     .append(" id=").append(slot.id).append("\n");
    dumpFacets(s, "    ", slot.facets);
    if (slot instanceof IrField)
    {
      IrField f = (IrField)slot;
      s.append("    type=").append(f.type).append(" arrayInit=").append(f.arrayInit)
       .append(" ctorLengthParam=").append(f.ctorLengthParam).append("\n");
      s.append("    define=").append(expr(f.define)).append("\n");
      s.append("    ctorLengthArg=").append(expr(f.ctorLengthArg)).append("\n");
    }
    else
    {
      IrMethod m = (IrMethod)slot;
      s.append("    ret=").append(m.ret).append(" params=(");
      for (int i=0; i<m.params.length; ++i)
      {
        if (i > 0) s.append(",");
        s.append(m.params[i]);
      }
      s.append(") nativeId=").append(m.nativeId).append(" maxLocals=").append(m.maxLocals).append("\n");
      if (m.code == null)
        s.append("    code=null\n");
      else
      {
        s.append("    code=").append(m.code.length).append("\n");
        for (int i=0; i<m.code.length; ++i)
        {
          IrOp op = m.code[i];
          s.append("      ").append(op.index).append(" ").append(op.opcode).append(" ")
           .append(SCode.name(op.opcode)).append(" [").append(op.arg).append("]\n");
        }
      }
    }
  }

  static void dumpFacets(StringBuilder s, String indent, Facets facets)
  {
    String[] keys = facets.keys();
    for (int i=0; i<keys.length; ++i)
    {
      Value v = facets.get(keys[i]);
      String code;
      try { code = v.toCode(); } catch (Exception e) { code = "!" + e; }
      s.append(indent).append("@").append(keys[i]).append(" ")
       .append(v == sedona.Bool.TRUE ? "TRUE" : v.getClass().getName()).append(" ").append(code).append("\n");
    }
  }

  static String expr(Expr e)
  {
    if (e == null) return "null";
    if (e instanceof Expr.Literal)
    {
      Expr.Literal lit = (Expr.Literal)e;
      String code;
      try { code = lit.toCodeString(); } catch (Exception x) { code = "!" + x; }
      return "Literal id=" + e.id + " type=" + e.type + " code=" + code + " loc=" + e.loc;
    }
    if (e instanceof Expr.Name)
    {
      Expr.Name n = (Expr.Name)e;
      return "Name " + n.name + " target=" + n.target + " loc=" + e.loc;
    }
    return e.getClass().getName();
  }

//////////////////////////////////////////////////////////////////////////
// IO
//////////////////////////////////////////////////////////////////////////

  static byte[] readAll(InputStream in) throws IOException
  {
    ByteArrayOutputStream out = new ByteArrayOutputStream();
    byte[] buf = new byte[8192];
    int n;
    while ((n = in.read(buf)) > 0) out.write(buf, 0, n);
    in.close();
    return out.toByteArray();
  }

  static void write(File f, String s) throws IOException
  {
    OutputStream out = new FileOutputStream(f);
    out.write(s.getBytes("UTF-8"));
    out.close();
  }
}
