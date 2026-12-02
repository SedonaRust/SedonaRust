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
import sedonac.steps.*;

/**
 * Differential test data generator for the front end (track C1) of the Rust sedonac
 * port.  Runs the ORIGINAL kit pipeline from sedonac.jar up to and including
 * ResolveFacets and dumps the resolved AST.
 *
 * usage (see crates/sedonac/tests/front_end.rs and gen-front-end.sh):
 *   java -Dsedona.home=<home> -cp sedona.jar:sedonac.jar:. GenFrontEnd <repoRoot> <home> <outDir> <kit.xml>...
 *
 * For every kit.xml (relative to <repoRoot>) writes <outDir>/<name>.txt where <name> is
 * the name of the directory holding the kit.xml.  -noOptimize is simulated for kit
 * directories whose name ends in "-noopt".
 *
 * The dump: the captured log, then "FAILED <first error>" and every recorded error, or
 * "THROWN <exception class> in <step>" for any other throwable; on success "OK" and every AST type
 * (in kit order after OrderAstTypes) with its facets, all its slots (declared and
 * inherited) and, for the declared ones, the field initializers and method bodies with
 * the type of every expression, the resolved slots, locals and folded constants; then
 * the slots of every IR type of the dependencies (Inherit maps those too).
 */
public class GenFrontEnd
{
  static String root, home;
  static boolean full = Boolean.getBoolean("frontend.static");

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

  static String run(File f) throws Exception
  {
    StringBuilder out = new StringBuilder();
    Capture cap = new Capture();
    // Normalize prints a warning to System.out
    PrintStream oldOut = System.out;
    System.setOut(new PrintStream(cap, true, "UTF-8"));
    Compiler c = new Compiler();
    c.log = new CompilerLog(new PrintStream(cap, true, "UTF-8"));
    c.input = f.getCanonicalFile();
    c.xml = XParser.make(f).parse();
    if (f.getParentFile().getName().endsWith("-noopt")) c.optimize = false;
    Class[] front = {
      InitKitCompile.class, ResolveDepends.class, ResolveIncludes.class, OrderIrTypes.class,
      ResolveIR.class, Parse.class, MountAstIntoNamespace.class, ResolveTypes.class,
      OrderAstTypes.class, Inherit.class, InstanceInit.class, Normalize.class,
      ResolveExpr.class, ConstFolding.class, ResolveFacets.class };
    // -Dfrontend.static=true: the rest of the front end too (track C2)
    Class[] back = {
      CheckErrors.class, NormalizeExpr.class, ResolveNatives.class, StaticAnalysis.class };
    Class[] steps = front;
    if (full)
    {
      steps = new Class[front.length + back.length];
      System.arraycopy(front, 0, steps, 0, front.length);
      System.arraycopy(back, 0, steps, front.length, back.length);
    }
    boolean ok = false;
    String stepName = "?";
    try
    {
      // steps are constructed right before they run in Compiler.compileKit (CompilerSupport
      // snapshots compiler.flat), so construct them lazily here too
      for (int i=0; i<steps.length; ++i)
      {
        stepName = steps[i].getSimpleName();
        CompilerStep s;
        try
        {
          s = (CompilerStep)steps[i].getConstructor(Compiler.class).newInstance(c);
        }
        catch (java.lang.reflect.InvocationTargetException e)
        {
          throw e.getCause();
        }
        s.run();
      }
      out.append(norm(cap.take()));
      ok = true;
    }
    catch (CompilerException e)
    {
      out.append(norm(cap.take()));
      out.append("FAILED " + norm(e.toLogString()) + "\n");
      CompilerException[] errs = c.errors();
      for (int i=0; i<errs.length; ++i)
        out.append("error " + norm(errs[i].toLogString()) + "\n");
    }
    catch (Throwable e)
    {
      out.append(norm(cap.take()));
      out.append("THROWN " + e.getClass().getName() + " in " + stepName + "\n");
    }
    finally
    {
      System.setOut(oldOut);
    }
    if (!ok) return out.toString();

    out.append("OK\n");
    KitDef k = c.ast;
    for (int i=0; i<k.types.length; ++i)
      type(out, k.types[i]);
    for (int i=0; i<c.kits.length; ++i)
    {
      IrType[] types = c.kits[i].types;
      for (int j=0; j<types.length; ++j)
      {
        out.append("irtype " + types[j].qname + " slots=");
        Slot[] slots = types[j].slots();
        for (int x=0; x<slots.length; ++x)
          out.append(x == 0 ? "" : ",").append(slots[x].qname());
        out.append("\n");
      }
    }
    return out.toString();
  }

////////////////////////////////////////////////////////////////
// Dump
////////////////////////////////////////////////////////////////

  static String hex(int i) { return Integer.toHexString(i); }

  static String loc(Location loc)
  {
    if (loc == null) return "null";
    return loc.line + ":" + loc.col;
  }

  static String t(Type t)
  {
    if (t == null) return "null";
    if (t instanceof ArrayType)
    {
      ArrayType a = (ArrayType)t;
      String len;
      if (a.len == null) len = "none";
      else if (a.len instanceof ArrayType.LiteralLen) len = "L" + a.len;
      else if (a.len instanceof ArrayType.DefineLen) len = "D" + (((ArrayType.DefineLen)a.len).field == null ? "null" : ((ArrayType.DefineLen)a.len).field.qname());
      else len = "U" + a.len;
      return t(a.of) + "[" + len + (a.isConst ? ",const" : "") + "]";
    }
    if (t instanceof UnresolvedType) return "Unresolved{" + ((UnresolvedType)t).name + "}";
    String kind;
    if (t instanceof IrType) kind = "Ir";
    else if (t instanceof PrimitiveType) kind = "P";
    else if (t instanceof StubType) kind = "Stub";
    else if (t instanceof TypeDef) kind = "Def";
    else kind = t.getClass().getName();
    return t.qname() + "@" + kind;
  }

  static String slot(Slot s)
  {
    if (s == null) return "null";
    String kind;
    if (s instanceof IrField) kind = "IrField";
    else if (s instanceof IrMethod) kind = "IrMethod";
    else if (s instanceof FieldDef) kind = "FieldDef";
    else kind = "MethodDef";
    return s.qname() + "@" + kind;
  }

  static String exprs(Expr[] a)
  {
    if (a == null) return "null";
    StringBuilder s = new StringBuilder("{");
    for (int i=0; i<a.length; ++i) s.append(i == 0 ? "" : ", ").append(expr(a[i]));
    return s.append("}").toString();
  }

  static String exprs(List a)
  {
    StringBuilder s = new StringBuilder("{");
    for (int i=0; i<a.size(); ++i) s.append(i == 0 ? "" : ", ").append(expr((Expr)a.get(i)));
    return s.append("}").toString();
  }

  static String var(Object v)
  {
    if (v instanceof ParamDef) { ParamDef p = (ParamDef)v; return "param " + p.index + " " + p.name; }
    Stmt.LocalDef l = (Stmt.LocalDef)v;
    return "local " + l.index + " " + l.name + "@" + loc(l.loc);
  }

  static String expr(Expr e)
  {
    if (e == null) return "null";
    String cls = e.getClass().getName();
    cls = cls.substring(cls.indexOf('$') + 1);
    StringBuilder s = new StringBuilder();
    s.append(cls).append('#').append(e.id).append('@').append(loc(e.loc)).append(':').append(t(e.type));
    if (!e.leave) s.append(" noleave");
    s.append('(');
    if (e instanceof Expr.Literal)
    {
      Object v = ((Expr.Literal)e).value;
      if (v instanceof Expr) s.append(expr((Expr)v));
      else s.append(TypeUtil.toCodeStringSafe(v));
    }
    else if (e instanceof Expr.Unary) s.append(expr(((Expr.Unary)e).operand));
    else if (e instanceof Expr.Binary) s.append(expr(((Expr.Binary)e).lhs)).append(", ").append(expr(((Expr.Binary)e).rhs));
    else if (e instanceof Expr.Cond) s.append(exprs(((Expr.Cond)e).operands));
    else if (e instanceof Expr.Ternary)
    {
      Expr.Ternary x = (Expr.Ternary)e;
      s.append(expr(x.cond)).append(", ").append(expr(x.trueExpr)).append(", ").append(expr(x.falseExpr));
    }
    else if (e instanceof Expr.Name)
    {
      Expr.Name n = (Expr.Name)e;
      s.append(expr(n.target)).append(", ").append(n.name);
      if (n.safeNav) s.append(", safeNav");
      if (e instanceof Expr.Param) s.append(", ").append(var(((Expr.Param)e).def));
      if (e instanceof Expr.Local) s.append(", ").append(var(((Expr.Local)e).def));
      if (e instanceof Expr.Field) s.append(", ").append(slot(((Expr.Field)e).field));
      if (e instanceof Expr.Call) s.append(", ").append(slot(((Expr.Call)e).method)).append(", ").append(exprs(((Expr.Call)e).args));
    }
    else if (e instanceof Expr.Index) s.append(expr(((Expr.Index)e).target)).append(", ").append(expr(((Expr.Index)e).index));
    else if (e instanceof Expr.Cast) s.append(expr(((Expr.Cast)e).target));
    else if (e instanceof Expr.InitArray) s.append(expr(((Expr.InitArray)e).field)).append(", ").append(expr(((Expr.InitArray)e).length));
    else if (e instanceof Expr.Interpolation)
    {
      Expr.Interpolation x = (Expr.Interpolation)e;
      s.append(exprs(x.parts)).append(x.callOk ? ", callOk" : "");
      if (full && x.printMethods != null)
      {
        s.append(", print={");
        for (int i=0; i<x.printMethods.length; ++i) s.append(i == 0 ? "" : ", ").append(slot(x.printMethods[i]));
        s.append("}");
      }
    }
    else if (e instanceof Expr.New) s.append(t(((Expr.New)e).of)).append(", ").append(expr(((Expr.New)e).arrayLength));
    else if (e instanceof Expr.Delete) s.append(expr(((Expr.Delete)e).target));
    return s.append(')').toString();
  }

  static void block(StringBuilder out, String indent, Block b)
  {
    if (b == null) { out.append(indent).append("null\n"); return; }
    out.append(indent).append("{ @").append(loc(b.loc)).append("\n");
    for (int i=0; i<b.stmts.size(); ++i)
      stmt(out, indent + "  ", (Stmt)b.stmts.get(i));
    out.append(indent).append("}\n");
  }

  static void stmt(StringBuilder out, String indent, Stmt s)
  {
    String cls = s.getClass().getName();
    cls = cls.substring(cls.indexOf('$') + 1);
    out.append(indent).append(cls).append('#').append(s.id).append('@').append(loc(s.loc));
    if (s.label != null) out.append(" label=").append(s.label);
    out.append(' ');
    String in = indent + "  ";
    switch (s.id)
    {
      case Stmt.EXPR_STMT: out.append(expr(((Stmt.ExprStmt)s).expr)).append("\n"); break;
      case Stmt.LOCAL_DEF:
        Stmt.LocalDef l = (Stmt.LocalDef)s;
        out.append(l.name + " " + t(l.type) + " index=" + l.index + " declared=" + l.declared + " init=" + expr(l.init) + "\n");
        break;
      case Stmt.RETURN:
        Stmt.Return r = (Stmt.Return)s;
        out.append("foreachDepth=" + r.foreachDepth + " " + expr(r.expr) + "\n");
        break;
      case Stmt.IF:
        Stmt.If x = (Stmt.If)s;
        out.append(expr(x.cond)).append("\n");
        block(out, in, x.trueBlock);
        if (x.falseBlock != null) block(out, in, x.falseBlock);
        break;
      case Stmt.FOR:
        Stmt.For f = (Stmt.For)s;
        out.append("cond=" + expr(f.cond) + " update=" + expr(f.update) + "\n");
        if (f.init != null) stmt(out, in, f.init);
        block(out, in, f.block);
        break;
      case Stmt.FOREACH:
        Stmt.Foreach fe = (Stmt.Foreach)s;
        out.append("array=" + expr(fe.array) + " length=" + expr(fe.length) + "\n");
        stmt(out, in, fe.local);
        block(out, in, fe.block);
        break;
      case Stmt.WHILE:
        out.append(expr(((Stmt.While)s).cond)).append("\n");
        block(out, in, ((Stmt.While)s).block);
        break;
      case Stmt.DO_WHILE:
        out.append(expr(((Stmt.DoWhile)s).cond)).append("\n");
        block(out, in, ((Stmt.DoWhile)s).block);
        break;
      case Stmt.ASSERT: out.append(expr(((Stmt.Assert)s).cond)).append("\n"); break;
      case Stmt.GOTO:
        Stmt.Goto g = (Stmt.Goto)s;
        out.append(g.destLabel + " -> " + (g.destStmt == null ? "null" : loc(g.destStmt.loc))).append("\n");
        break;
      case Stmt.SWITCH:
        Stmt.Switch sw = (Stmt.Switch)s;
        out.append(expr(sw.cond)).append("\n");
        for (int i=0; i<sw.cases.length; ++i)
        {
          out.append(in).append("case @" + loc(sw.cases[i].loc) + " " + expr(sw.cases[i].label) + "\n");
          if (sw.cases[i].block != null) block(out, in + "  ", sw.cases[i].block);
        }
        if (sw.defaultBlock != null)
        {
          out.append(in).append("default\n");
          block(out, in + "  ", sw.defaultBlock);
        }
        break;
      default: out.append("\n"); break;
    }
  }

  static void type(StringBuilder out, TypeDef t)
  {
    out.append("type " + t.qname + " @" + loc(t.loc) + " flags=" + hex(t.flags) + " id=" + t.id + " base=" + t(t.base) + " facets=" + t.facets() + "\n");
    Slot[] slots = t.slots();
    out.append("  slots");
    for (int i=0; i<slots.length; ++i) out.append(' ').append(slot(slots[i]));
    out.append("\n");
    SlotDef[] defs = t.slotDefs();
    for (int i=0; i<defs.length; ++i)
    {
      SlotDef s = defs[i];
      String common = " @" + loc(s.loc) + " flags=" + hex(s.flags) + " rt=" + hex(s.rtFlags()) + " synthetic=" + s.synthetic
        + " overrides=" + slot(s.overrides) + " facets=" + s.facets();
      if (s instanceof FieldDef)
      {
        FieldDef f = (FieldDef)s;
        out.append("  field " + f.name + " " + t(f.type) + common + " ctorLengthParam=" + f.ctorLengthParam + "\n");
        out.append("    init " + expr(f.init) + "\n");
        out.append("    ctorArgs " + exprs(f.ctorArgs) + "\n");
      }
      else
      {
        MethodDef m = (MethodDef)s;
        out.append("  method " + m.name + " " + t(m.ret) + common + " maxLocals=" + m.maxLocals + " initStmtIndex=" + m.initStmtIndex
          + (full ? " nativeId=" + m.nativeId : "") + "\n");
        for (int j=0; j<m.params.length; ++j)
          out.append("    param " + m.params[j].index + " " + m.params[j].name + " " + t(m.params[j].type) + "\n");
        if (m.code != null) block(out, "    ", m.code);
      }
    }
  }

  public static void main(String[] args) throws Exception
  {
    root = new File(args[0]).getCanonicalPath();
    home = new File(args[1]).getCanonicalPath();
    File outDir = new File(args[2]);
    outDir.mkdirs();
    for (int i=3; i<args.length; ++i)
    {
      File f = new File(root, args[i]);
      String name = f.getParentFile().getName();
      String s = run(f);
      Files.write(new File(outDir, name + ".txt").toPath(), s.getBytes(StandardCharsets.UTF_8));
    }
  }
}
