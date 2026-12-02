import java.io.*;

import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;
import sedona.Facets;
import sedona.xml.*;
import sedonac.*;
import sedonac.Compiler;
import sedonac.ast.*;
import sedonac.ir.*;
import sedonac.namespace.*;
import sedonac.scode.*;
import sedonac.steps.*;

/**
 * Differential test data generator for the namespace / kit-loading track of the Rust
 * sedonac port.  Runs the ORIGINAL steps from sedonac.jar and dumps what they produce.
 *
 * usage (see crates/sedonac/tests/kit_loading.rs for the full command):
 *   java -Dsedona.home=<home> -cp sedona.jar:sedonac.jar:. GenNamespace <repoRoot> <home> <outDir> <scode.xml>... -- <kit.xml>...
 *
 * <home> is a Sedona home holding lib/sedona.properties and the golden kits in
 * kits/<name>/<file>.kit, plus the fixture kits of tests/data/namespace/homekits
 * (tests/common builds the same one).  Every absolute path in the
 * output has <repoRoot> replaced by $ROOT and <home> by $HOME.
 *
 *   image-<name>.txt  InitImageCompile, ReadKits, FilterTestClasses, OrderIrTypes, ResolveIR
 *                     on every <name>.xml given before "--" (relative to <repoRoot>)
 *   kits.txt          InitKitCompile (section "init") then ResolveDepends + ResolveIncludes
 *                     (section "resolve") on every kit.xml given on the command line
 */
public class GenNamespace
{
  static String root, home;

  static String norm(String s)
  {
    if (s == null) return "null";
    return s.replace(root, "$ROOT").replace(home, "$HOME");
  }

  static class Capture extends ByteArrayOutputStream
  {
    String take()
    {
      String s = new String(toByteArray(), StandardCharsets.UTF_8);
      reset();
      return s;
    }
  }

  static Compiler newCompiler(Capture cap, File f) throws Exception
  {
    Compiler c = new Compiler();
    c.log = new CompilerLog(new PrintStream(cap, true, "UTF-8"));
    c.input = f.getCanonicalFile();
    c.xml = XParser.make(f).parse();
    return c;
  }


  static boolean run(StringBuilder out, Capture cap, Compiler c, CompilerStep[] steps)
  {
    try
    {
      for (int i=0; i<steps.length; ++i) steps[i].run();
      out.append(norm(cap.take()));
      return true;
    }
    catch (CompilerException e)
    {
      out.append(norm(cap.take()));
      out.append("FAILED " + norm(e.toLogString()) + "\n");
      CompilerException[] errs = c.errors();
      for (int i=0; i<errs.length; ++i)
        out.append("error " + norm(errs[i].toLogString()) + "\n");
      return false;
    }
    catch (Throwable e)
    {
      // e.g. the StackOverflowError of a dependency cycle (Main reports it as an
      // internal compiler error)
      out.append(norm(cap.take()));
      out.append("THROWN " + norm(e.toString()) + "\n");
      return false;
    }
  }

////////////////////////////////////////////////////////////////
// Types
////////////////////////////////////////////////////////////////

  static String kind(Type t)
  {
    if (t instanceof IrType) return "Ir";
    if (t instanceof ArrayType) return "Array";
    if (t instanceof PrimitiveType) return "Primitive";
    if (t instanceof StubType) return "Stub";
    if (t instanceof UnresolvedType) return "Unresolved";
    if (t instanceof TypeDef) return "Def";
    return t.getClass().getName();
  }

  static String t(Type t)
  {
    if (t == null) return "null";
    if (t instanceof ArrayType)
    {
      ArrayType a = (ArrayType)t;
      String len;
      if (a.len == null) len = "none";
      else if (a.len instanceof ArrayType.LiteralLen) len = "Literal:" + a.len;
      else if (a.len instanceof ArrayType.DefineLen) len = "Define:" + (((ArrayType.DefineLen)a.len).field == null ? "null" : a.len.toString());
      else len = "Unresolved:" + a.len;
      return "Array{" + t(a.of) + "," + len + "," + a.isConst + "}";
    }
    if (t instanceof UnresolvedType) return "Unresolved{" + ((UnresolvedType)t).name + "}";
    return t.qname() + "{" + kind(t) + "}";
  }

  static String slot(Slot s)
  {
    if (s == null) return "null";
    return s.qname() + "{" + (s instanceof IrField ? "IrField" : s instanceof IrMethod ? "IrMethod" : s.getClass().getName()) + "}";
  }

  static String expr(Expr e)
  {
    if (e == null) return "null";
    if (e instanceof Expr.Literal) return "Literal:" + TypeUtil.toCodeStringSafe(((Expr.Literal)e).value);
    if (e instanceof Expr.Field) return "Field:" + slot(((Expr.Field)e).field);
    if (e instanceof Expr.Name) return "Name:" + ((Expr.Name)e).name;
    return e.getClass().getName();
  }

  static String hex(int i) { return Integer.toHexString(i); }

  static void dumpType(StringBuilder out, IrType type)
  {
    out.append("type " + type.qname + " kit=" + type.kit.name + " id=" + type.id + " flags=" + hex(type.flags)
      + " base=" + t(type.base) + " facets=" + type.facets + "\n");
    for (int i=0; i<type.declared.length; ++i)
    {
      IrSlot s = type.declared[i];
      if (s instanceof IrField)
      {
        IrField f = (IrField)s;
        out.append("  field " + f.name + " flags=" + hex(f.flags) + " rt=" + hex(f.rtFlags) + " type=" + t(f.type)
          + " facets=" + f.facets + " arrayInit=" + f.arrayInit + " define=" + expr(f.define)
          + " ctorLengthParam=" + f.ctorLengthParam + " ctorLengthArg=" + expr(f.ctorLengthArg) + "\n");
      }
      else
      {
        IrMethod m = (IrMethod)s;
        StringBuilder p = new StringBuilder();
        for (int j=0; j<m.params.length; ++j) { if (j > 0) p.append(","); p.append(t(m.params[j])); }
        out.append("  method " + m.name + " flags=" + hex(m.flags) + " rt=" + hex(m.rtFlags) + " ret=" + t(m.ret)
          + " params=(" + p + ") facets=" + m.facets + " native=" + m.nativeId + " maxLocals=" + m.maxLocals
          + " code=" + (m.code == null ? "null" : String.valueOf(m.code.length)) + "\n");
        if (m.code != null)
        {
          for (int j=0; j<m.code.length; ++j)
          {
            IrOp op = m.code[j];
            int at = op.argType();
            if (at != SCode.typeArg && at != SCode.slotArg && at != SCode.methodArg && at != SCode.fieldArg) continue;
            Object r = op.resolvedArg;
            String rs = r == null ? "null" : r instanceof Type ? t((Type)r) : r instanceof Slot ? slot((Slot)r) : r.getClass().getName();
            out.append("    op " + j + " " + SCode.name(op.opcode) + " " + op.arg + " -> " + rs + "\n");
          }
        }
      }
    }
  }

  static String types(IrType[] a)
  {
    StringBuilder s = new StringBuilder();
    for (int i=0; i<a.length; ++i) s.append(" ").append(a[i].qname);
    return s.toString();
  }

  static String slots(IrSlot[] a)
  {
    StringBuilder s = new StringBuilder();
    for (int i=0; i<a.length; ++i) s.append(" ").append(a[i].qname);
    return s.toString();
  }

  static String nsKits(Namespace ns) throws Exception
  {
    java.lang.reflect.Field f = Namespace.class.getDeclaredField("kits");
    f.setAccessible(true);
    HashMap map = (HashMap)f.get(ns);
    StringBuilder s = new StringBuilder();
    for (Iterator it = map.keySet().iterator(); it.hasNext(); ) s.append(" ").append(it.next());
    return s.toString();
  }

////////////////////////////////////////////////////////////////
// Image
////////////////////////////////////////////////////////////////

  static String image(File f) throws Exception
  {
    StringBuilder out = new StringBuilder();
    Capture cap = new Capture();
    Compiler c = newCompiler(cap, f);
    boolean ok = run(out, cap, c, new CompilerStep[] {
      new InitImageCompile(c), new ReadKits(c), new FilterTestClasses(c), new OrderIrTypes(c), new ResolveIR(c) });

    SCodeImage im = c.image;
    if (im != null)
      out.append("image endian=" + im.endian + " blockSize=" + im.blockSize + " refSize=" + im.refSize
        + " main=" + im.main + " resume=" + im.resume + " debug=" + im.debug + " test=" + im.test
        + " armDouble=" + im.armDouble + "\n");
    if (!ok) return out.toString();

    for (int i=0; i<c.kits.length; ++i)
    {
      IrKit k = c.kits[i];
      out.append("kit " + k.name + " version=" + k.version + " test=" + k.test + " file=" + k.file
        + " loc=" + norm(String.valueOf(k.loc)) + " types=" + k.types.length + "\n");
    }
    out.append("nskits" + nsKits(c.ns) + "\n");
    out.append("stubs obj=" + t(c.ns.objType) + " str=" + t(c.ns.strType) + " type=" + t(c.ns.typeType) + "\n");

    IrFlat flat = c.flat;
    for (int i=0; i<flat.types.length; ++i) dumpType(out, flat.types[i]);
    out.append("flat.reflectiveTypes" + types(flat.reflectiveTypes) + "\n");
    out.append("flat.virtTypes" + types(flat.virtTypes) + "\n");
    out.append("flat.compTypes" + types(flat.compTypes) + "\n");
    out.append("flat.reflectiveSlots" + slots(flat.reflectiveSlots) + "\n");
    out.append("flat.fields" + slots(flat.fields) + "\n");
    out.append("flat.staticFields" + slots(flat.staticFields) + "\n");
    out.append("flat.logDefines" + slots(flat.logDefines) + "\n");
    out.append("flat.methods" + slots(flat.methods) + "\n");
    out.append("flat.staticInits" + slots(flat.staticInits) + "\n");
    return out.toString();
  }

////////////////////////////////////////////////////////////////
// Kits
////////////////////////////////////////////////////////////////

  static String kit(File f) throws Exception
  {
    StringBuilder out = new StringBuilder();
    out.append("== kit " + norm(f.getPath()) + "\n");
    out.append("-- init\n");
    Capture cap = new Capture();
    Compiler c = newCompiler(cap, f);
    boolean ok = run(out, cap, c, new CompilerStep[] { new InitKitCompile(c) });
    KitDef k = c.ast;
    if (k != null)
    {
      out.append("kitdef " + k.name + " vendor=" + k.vendor + " version=" + k.version + " description=" + k.description
        + " includeSource=" + k.includeSource + " doc=" + k.doc + " loc=" + norm(k.loc.toString()) + "\n");
      for (int i=0; i<k.depends.length; ++i)
        out.append("depend " + k.depends[i].depend + " loc=" + norm(k.depends[i].loc.toString()) + "\n");
      for (int i=0; i<k.includes.length; ++i)
      {
        IncludeDef inc = k.includes[i];
        out.append("include " + inc.depend + " loc=" + norm(inc.loc.toString()) + " types=" + inc.typeToSource.keySet() + "\n");
      }
      for (int i=0; i<k.natives.length; ++i)
        out.append("native " + k.natives[i].qname + " = " + k.natives[i].id + " loc=" + norm(k.natives[i].loc.toString()) + "\n");
    }
    if (c.sourceFiles != null)
      for (int i=0; i<c.sourceFiles.length; ++i)
        out.append("source " + norm(c.sourceFiles[i].file.getPath()) + " testOnly=" + c.sourceFiles[i].testOnly + "\n");
    if (!ok) return out.toString();

    out.append("-- resolve\n");
    ok = run(out, cap, c, new CompilerStep[] { new ResolveDepends(c), new ResolveIncludes(c) });
    if (c.kits != null)
      for (int i=0; i<c.kits.length; ++i)
      {
        IrKit x = c.kits[i];
        // a failed dependency leaves a null entry (always with a recorded error, so the
        // pipeline stops); the Rust port has no null entries
        if (x == null) continue;
        out.append("kit " + x.name + " version=" + x.version + " file=" + x.file + " loc=" + norm(String.valueOf(x.loc))
          + " types=" + (x.types == null ? "null" : String.valueOf(x.types.length)) + "\n");
      }
    out.append("nskits" + nsKits(c.ns) + "\n");
    if (ok)
    {
      out.append("asttypes " + k.types.length + "\n");
      for (int i=0; i<k.includes.length; ++i)
        out.append("include " + k.includes[i].depend + " source=" + k.includes[i].sourceKit.name + " types=" + k.includes[i].typeToSource + "\n");
    }
    return out.toString();
  }

  public static void main(String[] args) throws Exception
  {
    root = new File(args[0]).getCanonicalPath();
    home = new File(args[1]).getCanonicalPath();
    File outDir = new File(args[2]);
    outDir.mkdirs();

    // remaining args: <scode.xml>... -- <kit.xml>...
    int i = 3;
    for (; i<args.length && !args[i].equals("--"); ++i)
    {
      String name = new File(args[i]).getName();
      name = name.substring(0, name.length() - ".xml".length());
      String s = image(new File(root, args[i]));
      Files.write(new File(outDir, "image-" + name + ".txt").toPath(), s.getBytes(StandardCharsets.UTF_8));
    }

    StringBuilder kits = new StringBuilder();
    for (++i; i<args.length; ++i)
      kits.append(kit(new File(root, args[i])));
    Files.write(new File(outDir, "kits.txt").toPath(), kits.toString().getBytes(StandardCharsets.UTF_8));
  }
}
