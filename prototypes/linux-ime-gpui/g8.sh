app
K "click:330,400"
while IFS= read -r l; do K "$l" "@ff0d"; done < /tmp/ime/keys.txt
sleep 1; tail -1 $SPIKE_OUT > /tmp/ime/stress.out
