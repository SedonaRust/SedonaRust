import java.util.*;

/**
 * Differential test data for sedonac::util::java_sort (the java.util.TimSort port).
 * Sorts deterministic inputs with consistent and inconsistent comparators and prints
 * the permutations (or the exception), one case per line.
 *
 *   javac -d <tmp> GenSort.java && java -cp <tmp> GenSort > crates/sedonac/tests/data/sort/timsort.txt
 *
 * The inputs and comparators must match crates/sedonac/tests/java_sort.rs exactly.
 */
public class GenSort
{
  static long seed;
  static int next(int bound)
  {
    seed = seed * 6364136223846793005L + 1442695040888963407L;
    return (int)((seed >>> 33) % bound);
  }

  public static void main(String[] args)
  {
    int[] sizes = { 0, 1, 2, 3, 7, 31, 32, 33, 47, 64, 65, 100, 257, 1000, 3000 };
    for (int mode = 0; mode < 4; ++mode)
    {
      for (int si = 0; si < sizes.length; ++si)
      {
        final int n = sizes[si];
        seed = 1234 + mode * 1000 + n;
        Integer[] a = new Integer[n];
        for (int i = 0; i < n; ++i) a[i] = Integer.valueOf(next(mode == 3 ? 8 : 1000));
        final int m = mode;
        Comparator<Integer> c = new Comparator<Integer>()
        {
          public int compare(Integer x, Integer y)
          {
            int p = x.intValue(), q = y.intValue();
            switch (m)
            {
              case 0: return Integer.compare(p, q);                 // consistent
              case 1: return (p / 10) == (q / 10) ? 0 : (p < q ? -1 : 1); // consistent, many ties
              case 2: return ((p * 31 + q * 17) % 5) - 2;           // arbitrary
              default:                                              // like StaticInitComparator
                if (p == 0) return -1;
                if (q == 0) return 1;
                if (p == q) return 0;
                if ((p + q) % 3 == 0) return 0;
                return p < q ? 1 : -1;
            }
          }
        };
        StringBuilder sb = new StringBuilder();
        sb.append(mode).append(' ').append(n).append(':');
        try
        {
          Arrays.sort(a, c);
          for (int i = 0; i < n; ++i) sb.append(' ').append(a[i]);
        }
        catch (IllegalArgumentException e)
        {
          sb.append(" ERR ").append(e.getMessage());
        }
        System.out.println(sb);
      }
    }
  }
}
