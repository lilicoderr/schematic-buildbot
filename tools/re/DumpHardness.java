// Prints one line per block: "<name> <hardness> <1 if drops need the correct tool>".
// Run against the user's own remapped server jar (never committed):
//   java -cp "named-server.jar;<library jars>" DumpHardness.java > hardness.txt
import net.minecraft.SharedConstants;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.server.Bootstrap;

public class DumpHardness {
    public static void main(String[] args) {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        StringBuilder out = new StringBuilder();
        for (var block : BuiltInRegistries.BLOCK) {
            var state = block.defaultBlockState();
            out.append(BuiltInRegistries.BLOCK.getKey(block).getPath())
               .append(' ').append(state.getDestroySpeed(null, null))
               .append(' ').append(state.requiresCorrectToolForDrops() ? 1 : 0)
               .append('\n');
        }
        // Bootstrap wraps System.out in a logger, so write the raw stream.
        var raw = new java.io.PrintStream(new java.io.FileOutputStream(java.io.FileDescriptor.out), true);
        raw.print(out);
    }
}
