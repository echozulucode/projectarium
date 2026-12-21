Feature: Recommended cleanup
  As a developer reclaiming space
  I want verified build output selected for me
  So that Clean is one review and one confirmation

  Scenario: Accept verified output
    Given a developer has only verified build output
    When the developer opens ordinary cleanup
    Then all verified output is selected
    And a single explicit confirmation can permanently delete it

  Scenario: Keep a chosen folder
    Given the developer clears one recommended folder
    When the developer confirms cleanup
    Then only the remaining selection is deleted

  Scenario: An uncertain folder does not hold up the rest
    Given the project has verified output alongside an uncertain folder
    When the developer reviews cleanup
    Then the verified output is selected
    And the uncertain folder is listed as not cleaned with its reason
    And one confirmation deletes the verified output

  Scenario: Refuse stale approval
    Given a developer has reviewed verified output
    When a build changes the output before confirmation
    Then the earlier selection cannot be deleted

  Scenario: Clean leaves ignored scratch files to Deep clean
    Given a project contains ignored scratch files beside its build output
    When the developer reviews Clean
    Then the scratch files are not offered
    And Deep clean shows them in its larger total

  Scenario Outline: Verify a supported layout
    Given a project has <output>
    When the developer opens cleanup
    Then the verified folder is selected for permanent cleanup

    Examples:
      | output                                           |
      | installed npm dependencies                 |
      | a Python environment with compiled wheels  |
      | a Cargo workspace build                    |

  Scenario: Reject a changed project lock
    Given a developer reviews dependencies using the project lock
    When the project lock changes before confirmation
    Then the earlier review cannot authorize deletion

  @pa_7_2
  Scenario: Understand why nothing can be deleted
    Given the only output folder contains a tracked source file
    When the developer opens ordinary cleanup
    Then the review names the protected folder and the tracked file
    And the developer can open the containing folder to investigate
    And confirmation is unavailable

  @pa_7_2
  Scenario: Recheck a changed build without losing a choice
    Given the developer cleared one recommended folder
    And a different build folder changed during review
    When the developer requests a fresh review from the change notice
    Then the changed folder is identified with its current eligibility
    And the cleared folder remains unchecked
    And nothing is deleted without a new confirmation
