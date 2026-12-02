#include <stdio.h>
#include <stdlib.h>

/* Add up the command-line arguments and print the sum */
int main(int argc, char **argv)
{
  long sum = 0;

  for (int i = 1; i < argc; i++)
    {
      sum += atol(argv[i]);
    }

  printf("%ld\n", sum);

  return 0;
}
