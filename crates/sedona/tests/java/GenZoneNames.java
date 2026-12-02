import java.io.*;
import java.nio.charset.StandardCharsets;
import java.text.DateFormat;
import java.util.concurrent.*;
import java.text.SimpleDateFormat;
import java.time.*;
import java.time.zone.*;
import java.util.*;

/**
 * Generates crates/sedona/src/util/time_zone_names.rs: the short time zone names the JDK
 * prints for the `z` pattern letter of SimpleDateFormat, for every id of
 * TimeZone.getAvailableIDs() and every locale of DateFormat.getAvailableLocales() (and ROOT).
 * The offsets of the ids come from GenZoneRules.java.
 *
 * SimpleDateFormat.subFormat (PATTERN_ZONE_NAME, count < 4) calls
 * tz.getDisplayName(calendar.get(DST_OFFSET) != 0, TimeZone.SHORT, formatData.locale): the
 * name depends only on the zone id, the daylight flag at the instant and the locale (the
 * TimeZoneNameUtility cache is keyed by id and locale; the CLDR provider maps each id to one
 * metazone, there are no historical metazones).  This program records exactly that call, plus
 * the month names and zero digit SimpleDateFormat takes from the locale; the differential test
 * data (GenZoneTest.java) checks them against real SimpleDateFormat output.
 *
 * usage (Java 21, the runtime the original tools run on):
 *   javac -d /tmp/gzn crates/sedona/tests/java/GenZoneNames.java
 *   java -Dstdout.encoding=UTF-8 --add-exports java.base/sun.util.cldr=ALL-UNNAMED -cp /tmp/gzn GenZoneNames \
 *        > crates/sedona/src/util/time_zone_names.rs
 */
public class GenZoneNames
{
  public static void main(String[] args) throws Exception
  {
    String[] ids = TimeZone.getAvailableIDs();
    Arrays.sort(ids);
    if (args.length == 2 && args[0].equals("--names"))
    {
      // child: the names of one locale in a fresh JVM
      PrintStream out = new PrintStream(new FileOutputStream(FileDescriptor.out), true, "UTF-8");
      for (String n : names(ids, Locale.forLanguageTag(args[1]))) out.println(n);
      return;
    }

    // locales: every DateFormat locale (without extensions) plus ROOT
    TreeMap<String, Locale> locales = new TreeMap<>();
    locales.put(key(Locale.ROOT), Locale.ROOT);
    for (Locale a : DateFormat.getAvailableLocales())
    {
      // the locale as the JDK makes its default one from language, script, country and
      // variant: new Locale("th", "TH", "TH") adds the Thai digits extension itself
      Locale l = a.getScript().isEmpty() ? new Locale(a.getLanguage(), a.getCountry(), a.getVariant()) : a.stripExtensions();
      Locale prev = locales.put(key(l), l);
      if (prev != null && !prev.equals(l))
        throw new Exception("locales with the same key: " + l.toLanguageTag() + " " + prev.toLanguageTag());
    }

    // the languages CLDR has an alias for (sh -> sr-Latn, mo -> ro, ...): the JDK has no data
    // of their own, but their zone names are not the root locale's (the CLDR provider
    // supports them through the alias).  Names only: their month names follow the alias for
    // the bare language only (sh, not sh_RS), which the port does itself.
    Class<?> meta = Class.forName("sun.util.cldr.CLDRBaseLocaleDataMetaInfo");
    Map<?, ?> aliases = (Map<?, ?>)meta.getMethod("getLanguageAliasMap").invoke(meta.getDeclaredConstructor().newInstance());
    TreeMap<String, Locale> named = new TreeMap<>(locales);
    for (Object k : aliases.keySet())
    {
      String tag = (String)k;
      if (!tag.matches("[a-z]{2,3}")) continue;
      Locale l = new Locale(tag);
      if (named.containsKey(key(l))) continue;
      named.put(key(l), l);
    }

    // The names of each locale come from a JVM of its own: the CLDR provider fills in the
    // names it derives (GMT+hh:mm in the locale's digits, a parent locale's names) in arrays
    // it shares between locales, so in one JVM the result depends on the order of the
    // queries (th_TH_TH after th has th's ASCII digits).  A tool asks for its default
    // locale only.
    Map<String, Future<String[]>> fresh = new HashMap<>();
    ExecutorService pool0 = Executors.newFixedThreadPool(Runtime.getRuntime().availableProcessors());
    locales.put(key(Locale.US), Locale.US);
    named.put(key(Locale.US), Locale.US);
    for (Map.Entry<String, Locale> e : named.entrySet())
      fresh.put(e.getKey(), pool0.submit(() -> freshNames(ids, e.getValue())));
    pool0.shutdown();

    // tables, deduplicated; the en_US one is the base
    String[] base = fresh.get(key(Locale.US)).get();
    LinkedHashMap<List<String>, List<String>> tables = new LinkedHashMap<>();
    for (Map.Entry<String, Locale> e : named.entrySet())
      tables.computeIfAbsent(Arrays.asList(fresh.get(e.getKey()).get()), k -> new ArrayList<>()).add(e.getKey());

    // string pool
    LinkedHashMap<String, Integer> pool = new LinkedHashMap<>();
    for (String s : base) pool.computeIfAbsent(s, k -> pool.size());
    for (List<String> t : tables.keySet())
      for (String s : t) pool.computeIfAbsent(s, k -> pool.size());

    StringBuilder out = new StringBuilder();
    out.append("//! GENERATED by `crates/sedona/tests/java/GenZoneNames.java`; do not edit.\n");
    out.append("//!\n");
    out.append("//! The short zone names `SimpleDateFormat`'s `z` prints (`TimeZone.getDisplayName(daylight,\n");
    out.append("//! SHORT, locale)`) for every `TimeZone.getAvailableIDs()` id and every\n");
    out.append("//! `DateFormat.getAvailableLocales()` locale, and the month names and zero digit of each locale.\n");
    out.append("//! Generated on ").append(System.getProperty("java.runtime.version"))
       .append(" (tzdata ").append(ZoneRulesProvider.getVersions("UTC").lastKey()).append(").  Regenerate with:\n");
    out.append("//!\n");
    out.append("//! ```sh\n");
    out.append("//! javac -d /tmp/gzn crates/sedona/tests/java/GenZoneNames.java\n");
    out.append("//! java -Dstdout.encoding=UTF-8 --add-exports java.base/sun.util.cldr=ALL-UNNAMED -cp /tmp/gzn GenZoneNames \\\n");
    out.append("//!      > crates/sedona/src/util/time_zone_names.rs\n");
    out.append("//! ```\n\n");

    out.append("/// The Java zone ids, sorted, one per line.\n");
    out.append("pub(super) const IDS: &str = \"");
    for (int i=0; i<ids.length; ++i) out.append(i == 0 ? "" : "\\n").append(ids[i]);
    out.append("\";\n\n");

    out.append("/// The names, one per line.\n");
    out.append("pub(super) const POOL: &str = \"");
    int n = 0;
    for (String s : pool.keySet()) out.append(n++ == 0 ? "" : "\\n").append(rustEsc(s));
    out.append("\";\n\n");

    out.append("/// The `en_US` names: for each id (in `IDS` order) the standard then the daylight name, as\n");
    out.append("/// indices into `POOL`.\n");
    out.append("pub(super) const BASE: [u16; ").append(base.length).append("] = [");
    for (int i=0; i<base.length; ++i)
    {
      if (i % 24 == 0) out.append("\n    ");
      else out.append(' ');
      out.append(pool.get(base[i])).append(',');
    }
    out.append("\n];\n\n");

    out.append("/// The other tables: the locales using it (`language-script-country-variant`, space\n");
    out.append("/// separated) and how it differs from `BASE` (index into `BASE`, index into `POOL`).\n");
    out.append("pub(super) const TABLES: &[(&str, &[(u16, u16)])] = &[\n");
    for (Map.Entry<List<String>, List<String>> e : tables.entrySet())
    {
      List<String> t = e.getKey();
      out.append("    (\"").append(String.join(" ", e.getValue())).append("\", &[");
      int c = 0;
      for (int i=0; i<t.size(); ++i)
        if (!t.get(i).equals(base[i]))
        {
          if (c++ % 12 == 0) out.append("\n        ");
          else out.append(' ');
          out.append('(').append(i).append(", ").append(pool.get(t.get(i))).append("),");
        }
      out.append(c == 0 ? "]),\n" : "\n    ]),\n");
    }
    out.append("];\n\n");

    // month names and digits, which SimpleDateFormat takes from the same locale
    String[] baseFmt = format(Locale.US);
    LinkedHashMap<List<String>, List<String>> formats = new LinkedHashMap<>();
    for (Map.Entry<String, Locale> e : locales.entrySet())
    {
      String[] f = format(e.getValue());
      if (!Arrays.equals(f, baseFmt)) formats.computeIfAbsent(Arrays.asList(f), k -> new ArrayList<>()).add(e.getKey());
    }
    out.append("/// `SimpleDateFormat`'s short month names (`DateFormatSymbols.getShortMonths()`, `|`\n");
    out.append("/// separated) and zero digit (`DecimalFormatSymbols.getZeroDigit()`) of the locales\n");
    out.append("/// (`language-script-country-variant`, space separated) where they differ from `en_US`'s\n");
    out.append("/// (`Jan|Feb|...`, `0`).\n");
    out.append("pub(super) const FORMATS: &[(&str, &str, char)] = &[\n");
    for (Map.Entry<List<String>, List<String>> e : formats.entrySet())
    {
      List<String> f = e.getKey();
      out.append("    (\"").append(String.join(" ", e.getValue())).append("\", \"")
         .append(rustEsc(String.join("|", f.subList(0, 12)))).append("\", '").append(rustEsc(f.get(12))).append("'),\n");
    }
    out.append("];\n");
    System.out.print(out);
  }

  static String[] format(Locale l) throws Exception
  {
    String[] r = Arrays.copyOf(java.text.DateFormatSymbols.getInstance(l).getShortMonths(), 13);
    for (int i=0; i<12; ++i)
      if (r[i].isEmpty() || r[i].contains("|")) throw new Exception(l + ": month " + r[i]);
    // what SimpleDateFormat's number format uses for the numeric fields
    java.text.DecimalFormat df = (java.text.DecimalFormat)java.text.NumberFormat.getIntegerInstance(l);
    r[12] = "" + df.getDecimalFormatSymbols().getZeroDigit();
    return r;
  }

  static String key(Locale l)
  {
    return l.getLanguage() + "-" + l.getScript() + "-" + l.getCountry() + "-" + l.getVariant();
  }

  static String[] freshNames(String[] ids, Locale l) throws Exception
  {
    ProcessBuilder pb = new ProcessBuilder(System.getProperty("java.home") + "/bin/java",
      "-cp", System.getProperty("java.class.path"), "GenZoneNames", "--names", l.toLanguageTag());
    pb.redirectError(ProcessBuilder.Redirect.INHERIT);
    Process p = pb.start();
    String[] r = new String(p.getInputStream().readAllBytes(), StandardCharsets.UTF_8).split("\n", -1);
    if (p.waitFor() != 0 || r.length != ids.length * 2 + 1) throw new Exception("names of " + l.toLanguageTag());
    return Arrays.copyOf(r, ids.length * 2);
  }

  static String[] names(String[] ids, Locale l)
  {
    String[] r = new String[ids.length * 2];
    for (int i=0; i<ids.length; ++i)
    {
      TimeZone tz = TimeZone.getTimeZone(ids[i]);
      r[2*i] = tz.getDisplayName(false, TimeZone.SHORT, l);
      r[2*i+1] = tz.getDisplayName(true, TimeZone.SHORT, l);
    }
    return r;
  }

  static String rustEsc(String s)
  {
    StringBuilder b = new StringBuilder();
    for (int i=0; i<s.length(); )
    {
      int c = s.codePointAt(i);
      i += Character.charCount(c);
      if (c == '"' || c == '\\') b.append('\\').append((char)c);
      else if (c < 0x20 || c == 0x7f || Character.getType(c) == Character.FORMAT || Character.isWhitespace(c) && c != ' ' || Character.isSpaceChar(c) && c != ' ')
        b.append(String.format("\\u{%x}", c));
      else b.appendCodePoint(c);
    }
    return b.toString();
  }
}
